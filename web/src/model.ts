export type XY = [number, number];

export interface Node {
  id: string;
  voltage: 'HTA' | 'BT';
  scope: string | null;
  xy: XY | null;
}

export interface Terminal {
  role: string;
  node: string;
}

export interface Asset {
  id: string;
  kind: string;
  name: string;
  parent: string | null;
  state: 'ouvert' | 'ferme' | null;
  prm: string | null;
  line: XY[] | null;
  diagram: XY | null;
  terminals: Terminal[];
}

export interface Network {
  nodes: Node[];
  assets: Asset[];
}

const labels: Record<string, string> = {
  poste_source: 'Poste source',
  poste_hta_bt: 'Poste HTA/BT',
  troncon_hta_aerien: 'Tronçon HTA aérien',
  troncon_hta_souterrain: 'Tronçon HTA souterrain',
  troncon_bt_aerien: 'Tronçon BT aérien',
  troncon_bt_souterrain: 'Tronçon BT souterrain',
  interrupteur_hta_aerien: 'Interrupteur aérien',
  interrupteur_hta_interne: 'Interrupteur interne',
  boite_jonction_hta: 'Boîte de jonction HTA',
  emergence_bt: 'Émergence BT',
  colonne_montante: 'Colonne montante',
  liaison_colonne_bt: 'Liaison de colonne',
  transformateur_hta_bt: 'Transformateur HTA/BT',
  tableau_hta: 'Tableau HTA',
  tableau_bt: 'Tableau BT',
  point_raccordement: 'Point de raccordement',
};

export function kindLabel(kind: string): string {
  return labels[kind] ?? kind;
}

export function element<K extends keyof HTMLElementTagNameMap>(
  tag: K, text?: string, className?: string,
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (className) node.className = className;
  return node;
}

export function dom<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error('Élément manquant : ' + id);
  return node as T;
}
