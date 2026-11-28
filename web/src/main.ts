import './style.css';
import { componentsFor, makeDiagram, positionFor } from './diagram';
import { makeMap } from './map';
import { dom, element, kindLabel, type Asset, type Network, type Node, type Terminal, type XY } from './model';

const search = dom<HTMLInputElement>('search');
const assetList = dom('asset-list');
const details = dom('details');
const status = dom('status');
const mapTab = dom<HTMLButtonElement>('map-tab');
const diagramTab = dom<HTMLButtonElement>('diagram-tab');
let network: Network = { assets: [], nodes: [] };
let assets = new Map<string, Asset>();
let nodes = new Map<string, Node>();
let selected: string | null = null;
let diagramParent: string | null = null;
let diagramVisible = false;
let saving = false;
let draft: { asset: string; vertices: XY[] } | null = null;
const diagram = makeDiagram(selectAsset);
const map = makeMap(selectAsset, addVertex);

function notice(message: string, error = false) {
  status.textContent = message;
  status.classList.toggle('error', error);
}

async function request<T>(path: string, method = 'GET', payload?: unknown): Promise<T> {
  const response = await fetch('/api' + path, {
    method, cache: 'no-store',
    headers: payload === undefined ? undefined : { 'Content-Type': 'application/json' },
    body: payload === undefined ? undefined : JSON.stringify(payload),
  });
  if (!response.ok) {
    const text = await response.text();
    let message = text || 'Échec de la requête (' + response.status + ').';
    try { message = (JSON.parse(text) as { error?: string }).error ?? message; } catch { /* Plain response. */ }
    throw new Error(message);
  }
  return response.status === 204 ? undefined as T : await response.json() as T;
}

async function reload() {
  network = await request<Network>('/network');
  assets = new Map(network.assets.map((asset) => [asset.id, asset]));
  nodes = new Map(network.nodes.map((node) => [node.id, node]));
  map.load(network);
  updateDraft();
  render();
}

async function change(path: string, method: string, payload: unknown, message: string, after?: () => void) {
  if (saving) return;
  saving = true;
  notice('Enregistrement…');
  try {
    await request(path, method, payload);
    after?.();
    await reload();
    notice(message);
  } catch (error) {
    notice(error instanceof Error ? error.message : 'Enregistrement impossible.', true);
  } finally {
    saving = false;
  }
}

function assetPath(asset: Asset) {
  return '/assets/' + encodeURIComponent(asset.id);
}

function selectAsset(id: string) {
  const asset = assets.get(id);
  if (!asset) return;
  if (draft && draft.asset !== id) {
    cancelDraft();
    notice('Tracé en cours annulé.');
  }
  selected = id;
  diagramParent = asset.parent ?? (
    asset.kind === 'poste_hta_bt' || asset.kind === 'colonne_montante' ? asset.id : null
  );
  if (!diagramParent) diagramVisible = false;
  else if (asset.parent) diagramVisible = true;
  render();
}

const normalize = (text: string) => text.toLocaleLowerCase('fr').normalize('NFD').replace(/\p{M}/gu, '');

function renderList() {
  const query = normalize(search.value.trim());
  const results = network.assets.filter((asset) => query
    ? normalize([asset.name, asset.id, asset.prm, kindLabel(asset.kind)].join(' ')).includes(query)
    : !asset.parent);
  dom('count').textContent = String(results.length);
  assetList.replaceChildren();
  for (const asset of results) {
    const item = element('li');
    const button = element('button', undefined, 'asset-item');
    button.type = 'button';
    button.dataset.asset = asset.id;
    button.setAttribute('aria-current', String(asset.id === selected));
    button.append(element('strong', asset.name), element('span', kindLabel(asset.kind)));
    button.addEventListener('click', () => selectAsset(asset.id));
    item.append(button);
    assetList.append(item);
  }
  if (!results.length) assetList.append(element('li', 'Aucun ouvrage trouvé.', 'empty-list'));
}

function render() {
  renderList();
  map.select(selected);
  const parent = diagramParent ? assets.get(diagramParent) : undefined;
  diagramTab.hidden = parent === undefined;
  diagramTab.setAttribute('aria-pressed', String(diagramVisible));
  mapTab.setAttribute('aria-pressed', String(!diagramVisible));
  dom('map-view').hidden = diagramVisible;
  dom('diagram-view').hidden = !diagramVisible;
  dom('view-context').textContent = diagramVisible ? 'Schéma électrique' : 'Lambert-93 · EPSG:2154';
  if (diagramVisible && parent) diagram(parent, network.assets, nodes, selected);
  else map.resize();
  renderDetails();
}

function button(text: string, action: () => void, className = '') {
  const result = element('button', text, className);
  result.type = 'button';
  result.addEventListener('click', action);
  return result;
}

function field(label: string, input: HTMLElement) {
  const wrapper = element('label', undefined, 'field');
  wrapper.append(element('span', label), input);
  return wrapper;
}

function group(title: string) {
  const section = element('section', undefined, 'detail-group');
  section.append(element('h3', title));
  return section;
}

function metadata(asset: Asset) {
  const form = element('form', undefined, 'edit-form');
  const name = element('input');
  name.value = asset.name;
  name.maxLength = 160;
  name.required = true;
  form.append(field('Nom', name));
  const state = element('select');
  if (asset.state) {
    state.add(new Option('Ouvert', 'ouvert'));
    state.add(new Option('Fermé', 'ferme'));
    state.value = asset.state;
    form.append(field('État', state));
  }
  const prm = element('input');
  if (asset.kind === 'point_raccordement') {
    prm.value = asset.prm ?? '';
    prm.maxLength = 40;
    form.append(field('Référence PRM', prm));
  }
  const submit = element('button', 'Enregistrer la fiche');
  submit.type = 'submit';
  form.append(submit);
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    void change(assetPath(asset), 'PATCH', { name: name.value, state: state.value || null, prm: prm.value || null },
      'Fiche enregistrée.');
  });
  return form;
}

function nodeChoices(asset: Asset, terminal: Terminal) {
  const current = nodes.get(terminal.node);
  const interfaces = asset.parent ? assets.get(asset.parent)?.terminals.map((item) => item.node) ?? [] : [];
  const used = asset.terminals.filter((item) => item.role !== terminal.role).map((item) => item.node);
  return network.nodes.filter((node) => node.voltage === current?.voltage && !used.includes(node.id)
    && (node.scope === asset.parent || (node.scope === null && interfaces.includes(node.id))));
}

function terminals(asset: Asset) {
  const section = group('Raccordements');
  for (const terminal of asset.terminals) {
    const current = nodes.get(terminal.node);
    const row = element('div', undefined, 'terminal');
    const title = terminal.role.toUpperCase() + (current ? ' · ' + current.voltage : '');
    const select = element('select');
    const options = nodeChoices(asset, terminal);
    for (const node of options) select.add(new Option(node.id, node.id));
    select.value = terminal.node;
    const locked = network.assets.some((child) =>
      child.parent === asset.id && child.terminals.some((entry) => entry.node === terminal.node));
    select.disabled = locked || options.length < 2;
    const apply = button('Appliquer', () => void change(
      assetPath(asset) + '/terminals/' + encodeURIComponent(terminal.role),
      'PUT', { node: select.value }, 'Raccordement enregistré.',
    ));
    apply.disabled = true;
    select.addEventListener('change', () => { apply.disabled = select.value === terminal.node; });
    row.append(field(title, select));
    if (locked) row.append(element('small', 'Interface utilisée par le schéma interne.', 'muted'));
    else if (options.length > 1) row.append(apply);
    section.append(row);
  }
  return section;
}

function updateDraft() {
  const line = draft ? assets.get(draft.asset)?.line : null;
  if (line && draft) map.drawDraft([line[0], ...draft.vertices, line[line.length - 1]]);
  else map.drawDraft(null);
  dom('map').classList.toggle('drawing', draft !== null);
}

function cancelDraft() {
  draft = null;
  updateDraft();
}

function addVertex([x, y]: XY) {
  if (draft === null) return false;
  if (saving) return true;
  if (draft.vertices.length >= 1000) {
    notice('Le tracé accepte jusqu’à 1 000 sommets.', true);
    return true;
  }
  draft.vertices.push([Number(x.toFixed(2)), Number(y.toFixed(2))]);
  updateDraft();
  renderDetails();
  return true;
}

function shape(asset: Asset, line: XY[]) {
  const section = group('Tracé');
  if (draft?.asset !== asset.id) {
    section.append(button('Modifier le tracé', () => {
      draft = { asset: asset.id, vertices: line.slice(1, -1) };
      updateDraft();
      renderDetails();
    }));
    return section;
  }
  const vertices = draft.vertices;
  const count = vertices.length;
  section.append(element('p', 'Cliquez sur la carte pour ajouter des sommets du début vers la fin. Les extrémités suivent les nœuds raccordés.', 'muted'));
  const controls = element('div', undefined, 'shape-actions');
  controls.append(
    button('Annuler', () => { cancelDraft(); renderDetails(); }),
    button('Enregistrer le tracé', () => void change(
      assetPath(asset) + '/shape', 'PUT', { vertices }, 'Tracé enregistré.', cancelDraft,
    ), 'primary'),
  );
  section.append(controls);
  const list = element('ol', undefined, 'vertices');
  for (const [index, [x, y]] of vertices.entries()) {
    const item = element('li');
    const text = x.toFixed(2) + ' / ' + y.toFixed(2);
    const remove = button('Retirer', () => {
      vertices.splice(index, 1);
      updateDraft();
      renderDetails();
    });
    remove.setAttribute('aria-label', 'Retirer le sommet ' + (index + 1));
    item.append(element('span', text), remove);
    list.append(item);
  }
  section.append(element('p', count + (count === 1 ? ' sommet intermédiaire' : ' sommets intermédiaires'), 'muted'), list);
  return section;
}

function diagramPosition(asset: Asset, parent: Asset) {
  const section = group('Position dans le schéma');
  const [x, y] = positionFor(asset, componentsFor(parent, network.assets), parent);
  const form = element('form', undefined, 'edit-form');
  const inputs = [x, y].map((value) => {
    const input = element('input');
    input.type = 'number';
    input.min = '0';
    input.max = '100';
    input.step = 'any';
    input.required = true;
    input.value = String(Number(value.toFixed(2)));
    return input;
  });
  const positions = element('div', undefined, 'position-fields');
  positions.append(field('X (%)', inputs[0]), field('Y (%)', inputs[1]));
  const submit = element('button', 'Déplacer le composant');
  submit.type = 'submit';
  form.append(positions, submit);
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    void change(assetPath(asset) + '/diagram', 'PUT', {
      x: inputs[0].valueAsNumber, y: inputs[1].valueAsNumber,
    }, 'Position enregistrée.');
  });
  section.append(form);
  return section;
}

function renderDetails() {
  details.replaceChildren();
  const asset = selected ? assets.get(selected) : undefined;
  if (!asset) {
    details.append(element('p', 'Sélectionnez un ouvrage dans la liste ou sur la carte.', 'muted'));
    return;
  }
  const identity = element('div', undefined, 'identity');
  identity.append(element('p', kindLabel(asset.kind), 'kind'), element('h3', asset.name), element('code', asset.id));
  details.append(identity);
  if (asset.parent) {
    const parent = assets.get(asset.parent);
    if (parent) {
      details.append(button(parent.name, () => selectAsset(parent.id), 'subtle'));
      details.append(diagramPosition(asset, parent));
    }
  } else if (diagramParent === asset.id && !diagramVisible) {
    details.append(button('Ouvrir le schéma interne', () => { diagramVisible = true; render(); }, 'subtle'));
  }
  const properties = group('Propriétés');
  properties.append(metadata(asset));
  details.append(properties, terminals(asset));
  if (asset.line) details.append(shape(asset, asset.line));
}

search.addEventListener('input', renderList);
dom('fit').addEventListener('click', map.fit);
mapTab.addEventListener('click', () => { diagramVisible = false; render(); });
diagramTab.addEventListener('click', () => { diagramVisible = true; render(); });
for (const input of document.querySelectorAll<HTMLInputElement>('input[data-layer]')) {
  const layer = input.dataset.layer;
  if (layer === 'hta' || layer === 'bt' || layer === 'assets' || layer === 'nodes') {
    input.addEventListener('change', () => map.show(layer, input.checked));
  }
}
void reload().then(() => {
  map.fit();
  notice('Réseau chargé · ' + network.assets.length + ' ouvrages');
}).catch((error: unknown) => notice(error instanceof Error ? error.message : 'Chargement impossible.', true));
