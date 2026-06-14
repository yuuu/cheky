import Konva from "konva";
import type { Tool } from "./stores";

/**
 * The core of the annotation editor. Holds the captured image in a background layer and
 * the annotations in a layer above it, all as Konva objects (non-destructive editing, E-09).
 *
 * Coordinate system: the background image's physical pixels are the internal coordinates;
 * the whole stage is scaled down by `displayScale` for display (fit-to-view). On export,
 * a full-resolution PNG is produced with `pixelRatio = 1 / displayScale`.
 *
 * For legibility, every annotation gets an opaque white outline:
 * - Text … white stroke + fillAfterStrokeEnabled
 * - Shapes / lines / arrows … a "thick white copy" is layered behind in `outlineLayer` (a real object, not a shadow)
 *
 * Lines and arrows are edited by dragging the anchors at both endpoints, not by box transform.
 */
export class ChekyEditor {
  private stage: Konva.Stage;
  private bgLayer: Konva.Layer;
  private outlineLayer: Konva.Layer;
  private layer: Konva.Layer;
  private tr: Konva.Transformer;
  private bgImage: Konva.Image | null = null;

  private tool: Tool = "select";
  private color = "#ff3b30";
  private strokeWidth = 4;
  private fontSize = 28;

  private imgW = 0;
  private imgH = 0;
  private displayScale = 1;

  private drawing = false;
  private current: Konva.Shape | null = null;
  private startPos = { x: 0, y: 0 };

  /** Endpoint anchors shown for the selected line/arrow. */
  private anchors: Konva.Circle[] = [];
  private anchoredNode: Konva.Line | null = null;

  private history: string[] = [];
  private histIndex = -1;

  /** Called when Undo/Redo availability or the selection state changes. */
  onChange?: () => void;
  /** Called when the tool switches internally (e.g. auto-switching to "select" after drawing). */
  onToolChange?: (t: Tool) => void;

  constructor(container: HTMLDivElement) {
    this.stage = new Konva.Stage({ container, width: 10, height: 10 });
    this.bgLayer = new Konva.Layer({ listening: false });
    this.outlineLayer = new Konva.Layer({ listening: false });
    this.layer = new Konva.Layer();
    this.stage.add(this.bgLayer);
    this.stage.add(this.outlineLayer);
    this.stage.add(this.layer);

    this.tr = new Konva.Transformer({
      rotateEnabled: true,
      borderStroke: "#4a90d9",
      anchorStroke: "#4a90d9",
      anchorFill: "#ffffff",
      anchorSize: 8,
    });
    this.layer.add(this.tr);
    // Transformer transforms do not bubble up to the stage, so bind directly
    this.tr.on("transform", () => this.syncOutlines());
    this.tr.on("transformend", () => this.pushHistory());

    this.bindEvents();
  }

  // --- External settings --------------------------------------------------

  setTool(t: Tool) {
    this.tool = t;
    const selectable = t === "select";
    this.annotationNodes().forEach((n) => n.draggable(selectable));
    if (!selectable) this.deselect();
    this.stage.container().style.cursor = selectable ? "default" : "crosshair";
    this.layer.batchDraw();
    this.onToolChange?.(t);
    this.onChange?.();
  }

  setColor(c: string) {
    this.color = c;
    this.selectedShapes().forEach((n) => {
      if (n instanceof Konva.Text) {
        n.fill(c);
      } else {
        n.stroke(c);
        if (n instanceof Konva.Arrow) n.fill(c);
      }
      this.decorate(n);
    });
    this.syncOutlines();
    this.layer.batchDraw();
  }

  setStrokeWidth(w: number) {
    this.strokeWidth = w;
    this.selectedShapes().forEach((n) => {
      if (!(n instanceof Konva.Text)) {
        n.strokeWidth(w);
        this.decorate(n);
      }
    });
    this.syncOutlines();
    this.layer.batchDraw();
  }

  setFontSize(s: number) {
    this.fontSize = s;
    this.selectedShapes().forEach((n) => {
      if (n instanceof Konva.Text) {
        n.fontSize(s);
        this.decorate(n);
      }
    });
    this.layer.batchDraw();
  }

  /** Decoration applied to the node itself (e.g. text's white stroke). Shapes do not use shadows. */
  private decorate(node: Konva.Shape) {
    if (node instanceof Konva.Text) {
      node.stroke("#ffffff");
      node.strokeWidth(Math.max(3, node.fontSize() * 0.16));
      node.fillAfterStrokeEnabled(true);
      node.lineJoin("round");
    } else {
      node.shadowEnabled(false);
    }
  }

  /** Create a "thick white copy" in the back layer to draw an opaque white outline. */
  private syncOutlines() {
    this.outlineLayer.destroyChildren();
    for (const n of this.annotationNodes()) {
      if (!(n instanceof Konva.Shape)) continue;
      if (n instanceof Konva.Text) continue; // Text is outlined by its own white stroke
      const clone = n.clone() as Konva.Shape;
      clone.listening(false);
      clone.draggable(false);
      clone.shadowEnabled(false);
      const base = n.strokeWidth() || 1;
      const extra = Math.max(4, base * 0.9); // ~extra/2 white border on each side
      clone.stroke("#ffffff");
      clone.strokeWidth(base + extra);
      if (clone instanceof Konva.Arrow && n instanceof Konva.Arrow) {
        clone.fill("#ffffff");
        clone.pointerLength(n.pointerLength() + extra);
        clone.pointerWidth(n.pointerWidth() + extra);
      }
      this.outlineLayer.add(clone);
    }
    this.outlineLayer.batchDraw();
  }

  // --- Image loading ------------------------------------------------------

  loadImage(dataUrl: string, width: number, height: number) {
    const imageObj = new Image();
    imageObj.onload = () => {
      this.imgW = width;
      this.imgH = height;
      this.bgLayer.destroyChildren();
      this.bgImage = new Konva.Image({ image: imageObj, x: 0, y: 0, width, height });
      this.bgLayer.add(this.bgImage);

      // Clear annotations
      this.deselect();
      this.annotationNodes().forEach((n) => n.destroy());
      this.syncOutlines();

      this.fit();
      this.history = [];
      this.histIndex = -1;
      this.pushHistory();
      this.onChange?.();
    };
    imageObj.src = dataUrl;
  }

  /** Scale the stage down to fit the display area. */
  fit() {
    if (!this.imgW || !this.imgH) return;
    const cont = this.stage.container();
    const availW = cont.clientWidth || this.imgW;
    const availH = cont.clientHeight || this.imgH;
    const scale = Math.min(availW / this.imgW, availH / this.imgH, 1);
    this.displayScale = scale;
    this.stage.scale({ x: scale, y: scale });
    this.stage.width(this.imgW * scale);
    this.stage.height(this.imgH * scale);
    this.stage.batchDraw();
    if (this.anchoredNode) this.positionAnchors();
  }

  hasImage(): boolean {
    return this.bgImage !== null;
  }

  // --- Events -------------------------------------------------------------

  private bindEvents() {
    this.stage.on("mousedown touchstart", (e) => this.onDown(e));
    this.stage.on("mousemove touchmove", () => this.onMove());
    this.stage.on("mouseup touchend", () => this.onUp());
    this.stage.on("click tap", (e) => this.onClick(e));
    this.stage.on("dblclick dbltap", (e) => {
      const t = e.target;
      if (t instanceof Konva.Text) this.editText(t);
    });
    // Make the white outline follow node dragging, and push history on commit
    this.stage.on("dragmove", () => this.syncOutlines());
    this.stage.on("dragend", (e) => {
      if (this.isAnchor(e.target)) return; // Anchor dragend is handled by a dedicated handler
      this.pushHistory();
    });
  }

  private onDown(e: Konva.KonvaEventObject<MouseEvent | TouchEvent>) {
    if (this.tool === "select") return;
    if (this.isAnchor(e.target)) return;
    const pos = this.stage.getRelativePointerPosition();
    if (!pos) return;
    this.startPos = pos;

    if (this.tool === "text") {
      const node = new Konva.Text({
        x: pos.x,
        y: pos.y,
        text: "Text",
        fontSize: this.fontSize,
        fill: this.color,
        draggable: false,
      });
      this.decorate(node);
      this.layer.add(node);
      this.layer.batchDraw();
      this.editText(node, true);
      return;
    }

    this.drawing = true;
    const common = {
      stroke: this.color,
      strokeWidth: this.strokeWidth,
      draggable: false,
    } as const;

    switch (this.tool) {
      case "arrow":
        this.current = new Konva.Arrow({
          ...common,
          points: [pos.x, pos.y, pos.x, pos.y],
          fill: this.color,
          pointerLength: Math.max(10, this.strokeWidth * 2.5),
          pointerWidth: Math.max(10, this.strokeWidth * 2.5),
          lineCap: "round",
          lineJoin: "round",
        });
        break;
      case "line":
        this.current = new Konva.Line({
          ...common,
          points: [pos.x, pos.y, pos.x, pos.y],
          lineCap: "round",
        });
        break;
      case "rect":
        this.current = new Konva.Rect({ ...common, x: pos.x, y: pos.y, width: 0, height: 0 });
        break;
      case "roundrect":
        this.current = new Konva.Rect({
          ...common,
          x: pos.x,
          y: pos.y,
          width: 0,
          height: 0,
          cornerRadius: 16,
        });
        break;
      case "ellipse":
        this.current = new Konva.Ellipse({
          ...common,
          x: pos.x,
          y: pos.y,
          radiusX: 0,
          radiusY: 0,
        });
        break;
    }
    if (this.current) {
      this.decorate(this.current);
      this.layer.add(this.current);
    }
  }

  private onMove() {
    if (!this.drawing || !this.current) return;
    const pos = this.stage.getRelativePointerPosition();
    if (!pos) return;
    const s = this.startPos;

    if (this.current instanceof Konva.Arrow || this.current instanceof Konva.Line) {
      this.current.points([s.x, s.y, pos.x, pos.y]);
    } else if (this.current instanceof Konva.Ellipse) {
      this.current.position({ x: (s.x + pos.x) / 2, y: (s.y + pos.y) / 2 });
      this.current.radiusX(Math.abs(pos.x - s.x) / 2);
      this.current.radiusY(Math.abs(pos.y - s.y) / 2);
    } else if (this.current instanceof Konva.Rect) {
      this.current.position({ x: Math.min(s.x, pos.x), y: Math.min(s.y, pos.y) });
      this.current.width(Math.abs(pos.x - s.x));
      this.current.height(Math.abs(pos.y - s.y));
    }
    this.syncOutlines();
    this.layer.batchDraw();
  }

  private onUp() {
    if (!this.drawing || !this.current) {
      this.drawing = false;
      return;
    }
    const node = this.current;
    this.drawing = false;
    this.current = null;

    // Discard shapes that are too small
    const box = node.getClientRect({ relativeTo: this.layer });
    if (box.width < 3 && box.height < 3) {
      node.destroy();
      this.syncOutlines();
      this.layer.batchDraw();
      return;
    }
    this.pushHistory();
    // After placing, always switch back to the "select" tool and select the placed object
    this.setTool("select");
    this.selectNode(node);
  }

  private onClick(e: Konva.KonvaEventObject<MouseEvent | TouchEvent>) {
    if (this.tool !== "select") return;
    const t = e.target;
    if (this.isAnchor(t)) return; // Anchor operations do not change the selection
    if (t === this.stage || t === this.bgImage) {
      this.deselect();
    } else if (t.getLayer() === this.layer && t.getClassName() !== "Transformer") {
      this.selectNode(t as Konva.Shape);
    }
    this.layer.batchDraw();
    this.onChange?.();
  }

  // --- Selection ----------------------------------------------------------

  private isAnchor(n: Konva.Node): boolean {
    return n.name() === "cheky-anchor";
  }

  /** The selected editable shapes (those under the Transformer + the line being anchor-edited). */
  private selectedShapes(): Konva.Shape[] {
    const nodes = [...(this.tr.nodes() as Konva.Shape[])];
    if (this.anchoredNode) nodes.push(this.anchoredNode);
    return nodes;
  }

  selectNode(node: Konva.Shape) {
    this.deselect();
    if (node instanceof Konva.Arrow || node instanceof Konva.Line) {
      this.attachAnchors(node);
    } else {
      this.tr.nodes([node]);
    }
    this.layer.batchDraw();
    this.onChange?.();
  }

  private deselect() {
    this.tr.nodes([]);
    this.detachAnchors();
  }

  /** Show draggable anchors at both endpoints of a line/arrow. */
  private attachAnchors(node: Konva.Line) {
    this.anchoredNode = node;
    const r = 7 / this.displayScale;
    const sw = 2 / this.displayScale;
    for (let i = 0; i < 2; i++) {
      const anchor = new Konva.Circle({
        name: "cheky-anchor",
        radius: r,
        fill: "#ffffff",
        stroke: "#4a90d9",
        strokeWidth: sw,
        draggable: true,
      });
      anchor.on("dragmove", () => {
        const pts = node.points();
        const idx = i * 2;
        pts[idx] = anchor.x() - node.x();
        pts[idx + 1] = anchor.y() - node.y();
        node.points(pts);
        this.syncOutlines();
        this.layer.batchDraw();
      });
      anchor.on("dragend", () => this.pushHistory());
      anchor.on("mouseenter", () => (this.stage.container().style.cursor = "pointer"));
      anchor.on("mouseleave", () => (this.stage.container().style.cursor = "default"));
      this.anchors.push(anchor);
      this.layer.add(anchor);
    }
    // When the whole line is dragged, make the anchors follow too
    node.on("dragmove.cheky", () => this.positionAnchors());
    this.positionAnchors();
  }

  private positionAnchors() {
    const node = this.anchoredNode;
    if (!node) return;
    const pts = node.points();
    for (let i = 0; i < this.anchors.length; i++) {
      this.anchors[i].position({ x: node.x() + pts[i * 2], y: node.y() + pts[i * 2 + 1] });
      this.anchors[i].radius(7 / this.displayScale);
      this.anchors[i].strokeWidth(2 / this.displayScale);
    }
  }

  private detachAnchors() {
    if (this.anchoredNode) this.anchoredNode.off("dragmove.cheky");
    this.anchors.forEach((a) => a.destroy());
    this.anchors = [];
    this.anchoredNode = null;
  }

  // --- Text editing (the standard pattern of overlaying a textarea) -------

  private editText(node: Konva.Text, isNew = false) {
    this.deselect();
    node.hide();
    this.layer.batchDraw();

    const scale = this.displayScale;
    const contRect = this.stage.container().getBoundingClientRect();
    const area = document.createElement("textarea");
    document.body.appendChild(area);
    area.value = node.text();
    Object.assign(area.style, {
      position: "fixed",
      top: `${contRect.top + node.y() * scale}px`,
      left: `${contRect.left + node.x() * scale}px`,
      fontSize: `${node.fontSize() * scale}px`,
      fontFamily: node.fontFamily(),
      color: node.fill() as string,
      lineHeight: "1.2",
      padding: "2px",
      margin: "0",
      border: "1px solid #4a90d9",
      background: "rgba(255,255,255,0.95)",
      outline: "none",
      resize: "none",
      overflow: "hidden",
      minWidth: "40px",
      zIndex: "2000",
    });
    area.focus();
    area.select();

    let done = false;
    const commit = () => {
      if (done) return;
      done = true;
      const value = area.value;
      area.remove();
      if (isNew && value.trim() === "") {
        node.destroy();
        this.layer.batchDraw();
        return;
      }
      node.text(value);
      node.show();
      this.layer.batchDraw();
      this.pushHistory();
      // After placing, always switch back to the "select" tool and select the placed text
      this.setTool("select");
      this.selectNode(node);
    };
    area.addEventListener("blur", commit);
    area.addEventListener("keydown", (ev) => {
      // Don't treat Enter / Escape during IME composition (e.g. confirming kanji conversion) as ending input
      if (ev.isComposing || ev.keyCode === 229) return;
      if (ev.key === "Enter" && !ev.shiftKey) {
        ev.preventDefault();
        area.blur();
      } else if (ev.key === "Escape") {
        if (isNew) area.value = "";
        else area.value = node.text();
        area.blur();
      }
    });
  }

  // --- Selection operations -----------------------------------------------

  deleteSelected() {
    const nodes = this.selectedShapes();
    if (nodes.length === 0) return;
    this.deselect();
    nodes.forEach((n) => n.destroy());
    this.syncOutlines();
    this.layer.batchDraw();
    this.pushHistory();
    this.onChange?.();
  }

  // --- History (Undo/Redo, E-10) ------------------------------------------

  private annotationNodes(): Konva.Node[] {
    return this.layer.getChildren(
      (n) => n.getClassName() !== "Transformer" && n.name() !== "cheky-anchor",
    );
  }

  private snapshot(): string {
    return JSON.stringify(this.annotationNodes().map((n) => n.toObject()));
  }

  private pushHistory() {
    this.syncOutlines();
    this.history = this.history.slice(0, this.histIndex + 1);
    this.history.push(this.snapshot());
    this.histIndex = this.history.length - 1;
    this.onChange?.();
  }

  private restore(json: string) {
    this.deselect();
    this.annotationNodes().forEach((n) => n.destroy());
    const arr = JSON.parse(json) as unknown[];
    for (const obj of arr) {
      const node = Konva.Node.create(obj as object) as Konva.Shape;
      node.draggable(this.tool === "select");
      this.layer.add(node);
    }
    this.syncOutlines();
    this.layer.batchDraw();
  }

  undo() {
    if (this.histIndex > 0) {
      this.histIndex--;
      this.restore(this.history[this.histIndex]);
      this.onChange?.();
    }
  }

  redo() {
    if (this.histIndex < this.history.length - 1) {
      this.histIndex++;
      this.restore(this.history[this.histIndex]);
      this.onChange?.();
    }
  }

  canUndo(): boolean {
    return this.histIndex > 0;
  }

  canRedo(): boolean {
    return this.histIndex < this.history.length - 1;
  }

  // --- Export -------------------------------------------------------------

  /** Return a full-resolution PNG as base64 (without the data: prefix). */
  exportBase64(): string {
    this.deselect();
    this.layer.batchDraw();
    const dataUrl = this.stage.toDataURL({
      pixelRatio: 1 / this.displayScale,
      mimeType: "image/png",
    });
    return dataUrl.replace(/^data:image\/png;base64,/, "");
  }

  destroy() {
    this.stage.destroy();
  }
}
