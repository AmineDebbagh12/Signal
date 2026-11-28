import { dom, element, kindLabel, type Asset, type Node, type XY } from './model';

const stationOrder = ['tableau_hta', 'interrupteur_hta_interne', 'transformateur_hta_bt', 'tableau_bt'];

export function componentsFor(parent: Asset, assets: Asset[]): Asset[] {
  return assets.filter((asset) => asset.parent === parent.id).sort((a, b) => {
    if (parent.kind !== 'poste_hta_bt') return a.id.localeCompare(b.id);
    return stationOrder.indexOf(a.kind) - stationOrder.indexOf(b.kind) || a.id.localeCompare(b.id);
  });
}

export function positionFor(asset: Asset, siblings: Asset[], parent: Asset): XY {
  if (asset.diagram) return asset.diagram;
  const index = siblings.indexOf(asset);
  if (parent.kind === 'poste_hta_bt' && siblings.length <= 4) {
    return [17 + index * 22, 49];
  }
  const columns = Math.min(3, siblings.length);
  const rows = Math.ceil(siblings.length / columns);
  return [18 + (index % columns) * 64 / Math.max(1, columns - 1),
    rows === 1 ? 49 : 24 + Math.floor(index / columns) * 53 / (rows - 1)];
}

export function makeDiagram(onSelect: (id: string) => void) {
  const board = dom('diagram-board');
  const canvas = dom<HTMLCanvasElement>('diagram-links');
  const labels = dom('diagram-components');
  let connected = new Map<string, XY[]>();
  let nodeLookup = new Map<string, Node>();

  function redraw() {
    const { width, height } = board.getBoundingClientRect();
    if (!width || !height) return;
    const ratio = window.devicePixelRatio || 1;
    canvas.width = width * ratio;
    canvas.height = height * ratio;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.scale(ratio, ratio);
    ctx.lineWidth = 2.5;
    for (const [nodeId, positions] of connected) {
      if (positions.length < 2) continue;
      const [x, y] = positions.reduce(([sumX, sumY], [px, py]) => [sumX + px, sumY + py], [0, 0]);
      const junction: XY = [x / positions.length * width / 100, y / positions.length * height / 100];
      const color = nodeLookup.get(nodeId)?.voltage === 'HTA' ? '#a95413' : '#087b7c';
      ctx.strokeStyle = color;
      ctx.beginPath();
      for (const [px, py] of positions) {
        ctx.moveTo(px * width / 100, py * height / 100);
        ctx.lineTo(...junction);
      }
      ctx.stroke();
      if (positions.length > 2) {
        ctx.fillStyle = color;
        ctx.beginPath();
        ctx.arc(...junction, 4, 0, 2 * Math.PI);
        ctx.fill();
      }
    }
  }
  new ResizeObserver(redraw).observe(board);

  function attach(node: string, position: XY) {
    if (!connected.has(node)) connected.set(node, []);
    connected.get(node)!.push(position);
  }

  function place(child: HTMLElement, [x, y]: XY) {
    child.style.left = x + '%';
    child.style.top = y + '%';
    labels.append(child);
  }

  return (parent: Asset, assets: Asset[], nodes: Map<string, Node>, selected: string | null) => {
    nodeLookup = nodes;
    connected = new Map();
    dom('diagram-title').textContent = parent.name;
    dom('diagram-legend').textContent = 'Interfaces extérieures · ' + parent.terminals.map(
      (terminal) => terminal.role.toUpperCase() + ' : ' + terminal.node,
    ).join(' · ');
    labels.replaceChildren();
    for (const [index, terminal] of parent.terminals.entries()) {
      const position: XY = [index === 0 ? 4.5 : 95.5, 49];
      attach(terminal.node, position);
      const label = element('span', terminal.role.toUpperCase(), 'boundary');
      label.title = terminal.node;
      place(label, position);
    }
    const siblings = componentsFor(parent, assets);
    for (const asset of siblings) {
      const position = positionFor(asset, siblings, parent);
      for (const terminal of asset.terminals) attach(terminal.node, position);
      const button = element('button', kindLabel(asset.kind), 'component');
      button.type = 'button';
      button.dataset.asset = asset.id;
      button.title = asset.name;
      button.append(element('small', asset.state === 'ouvert' ? 'Ouvert' : asset.id));
      button.setAttribute('aria-pressed', String(selected === asset.id));
      button.addEventListener('click', () => onSelect(asset.id));
      place(button, position);
    }
    redraw();
  };
}
