import 'ol/ol.css';
import OlMap from 'ol/Map.js';
import View from 'ol/View.js';
import Feature from 'ol/Feature.js';
import type Geometry from 'ol/geom/Geometry.js';
import Point from 'ol/geom/Point.js';
import LineString from 'ol/geom/LineString.js';
import Projection from 'ol/proj/Projection.js';
import VectorLayer from 'ol/layer/Vector.js';
import VectorSource from 'ol/source/Vector.js';
import { defaults, ScaleLine } from 'ol/control.js';
import { Circle, Fill, RegularShape, Stroke, Style, Text } from 'ol/style.js';
import { createEmpty, extend, isEmpty } from 'ol/extent.js';
import { dom, type Network, type XY } from './model';

type Layer = 'hta' | 'bt' | 'assets' | 'nodes';
type MapFeature = Feature<Geometry>;

export function makeMap(select: (id: string) => void, addVertex: (xy: XY) => boolean) {
  let selected: string | null = null;
  const layers = {
    hta: new VectorLayer({ source: new VectorSource<MapFeature>(), style: styleLine }),
    bt: new VectorLayer({ source: new VectorSource<MapFeature>(), style: styleLine }),
    assets: new VectorLayer({ source: new VectorSource<MapFeature>(), style: stylePoint, declutter: true }),
    nodes: new VectorLayer({ source: new VectorSource<MapFeature>(), visible: false, style: styleNode }),
  };
  const draft = new VectorSource<MapFeature>();
  const view = new View({
    center: [700350, 6600100],
    resolution: 1.7,
    maxResolution: 100,
    minResolution: 0.035,
    enableRotation: false,
    projection: new Projection({ code: 'EPSG:2154', units: 'm' }),
  });
  const map = new OlMap({
    target: 'map',
    view,
    layers: [
      layers.hta, layers.bt, layers.assets, layers.nodes,
      new VectorLayer({
        source: draft,
        style: (feature) => new Style({
          stroke: new Stroke({ color: '#9f3d92', width: 4 }),
          image: new Circle({ radius: 4, fill: new Fill({ color: '#fff' }), stroke: new Stroke({ color: '#9f3d92', width: 2 }) }),
          zIndex: feature.getGeometry()?.getType() === 'Point' ? 2 : 1,
        }),
      }),
    ],
    controls: defaults({
      rotate: false, attribution: false, zoomOptions: { zoomInTipLabel: 'Agrandir', zoomOutTipLabel: 'Réduire' },
    })
      .extend([new ScaleLine({ units: 'metric' })]),
  });

  map.on('singleclick', (event) => {
    const [x, y] = event.coordinate;
    if (addVertex([x, y])) return;
    map.forEachFeatureAtPixel(event.pixel, (feature) => {
      const id: unknown = feature.get('asset');
      if (typeof id === 'string') {
        select(id);
        return true;
      }
    }, { hitTolerance: 7 });
  });
  const output = dom('coordinates');
  map.on('pointermove', ({ coordinate: [x, y] }) => {
    output.textContent = 'X ' + x.toFixed(1) + ' · Y ' + y.toFixed(1) + ' m';
  });

  function styleLine(feature: { get(key: string): unknown }) {
    const active = feature.get('asset') === selected;
    const hta = feature.get('voltage') === 'HTA';
    return [
      new Style({ stroke: new Stroke({ color: active ? '#254452' : '#f8fbf9', width: active ? 9 : 7 }) }),
      new Style({ stroke: new Stroke({
        color: hta ? '#a95413' : '#087b7c',
        width: active ? 5 : 3.5,
        lineDash: feature.get('buried') ? [8, 6] : undefined,
      }) }),
    ];
  }

  function stylePoint(feature: { get(key: string): unknown }, resolution: number) {
    const kind = feature.get('kind');
    const active = feature.get('asset') === selected;
    const station = kind === 'poste_source' || kind === 'poste_hta_bt';
    const color = kind === 'poste_source' ? '#1e4048' : feature.get('state') === 'ouvert' ? '#aa5617' : '#187477';
    const fill = new Fill({ color: station ? color : '#fff' });
    const stroke = new Stroke({ color: active ? '#9f3d92' : color, width: active ? 4 : 2 });
    return new Style({
      zIndex: active ? 4 : station ? 3 : 1,
      image: station
        ? new RegularShape({ points: 4, angle: Math.PI / 4, radius: 9, fill, stroke })
        : new Circle({ radius: active ? 7 : 4.5, fill, stroke }),
      text: station && resolution < 4 || active ? new Text({
        text: String(feature.get('label')), offsetY: -17,
        font: '600 12px system-ui', fill: new Fill({ color: '#19383f' }),
        stroke: new Stroke({ color: '#f6f9f6', width: 4 }),
      }) : undefined,
    });
  }

  function styleNode() {
    return new Style({ image: new Circle({
      radius: 3, fill: new Fill({ color: '#fff' }), stroke: new Stroke({ color: '#3d5661', width: 1.5 }),
    }) });
  }

  function fit() {
    map.updateSize();
    const extent = createEmpty();
    for (const layer of Object.values(layers)) {
      const layerExtent = layer.getSource()!.getExtent();
      if (layer.getVisible() && layerExtent) extend(extent, layerExtent);
    }
    const sidePadding = Math.min(110, (map.getSize()?.[0] ?? 500) * 0.22);
    if (!isEmpty(extent)) view.fit(extent, { padding: [60, sidePadding, 70, sidePadding], maxZoom: 8 });
  }

  function load(network: Network) {
    const nodes = new Map(network.nodes.map((node) => [node.id, node]));
    for (const layer of Object.values(layers)) layer.getSource()!.clear();
    for (const asset of network.assets) {
      const node = nodes.get(asset.terminals[0]?.node);
      if (asset.line) {
        const voltage = node?.voltage ?? 'BT';
        layers[voltage === 'HTA' ? 'hta' : 'bt'].getSource()!.addFeature(new Feature({
          geometry: new LineString(asset.line), asset: asset.id, voltage, buried: asset.kind.endsWith('souterrain'),
        }));
      } else if (!asset.parent && node?.xy) {
        layers.assets.getSource()!.addFeature(new Feature({
          geometry: new Point(node.xy), asset: asset.id, kind: asset.kind, label: asset.name, state: asset.state,
        }));
      }
    }
    layers.nodes.getSource()!.addFeatures(network.nodes.flatMap((node) =>
      node.xy ? [new Feature({ geometry: new Point(node.xy) })] : [],
    ));
  }

  return {
    load, fit,
    resize: () => map.updateSize(),
    select(id: string | null) {
      selected = id;
      for (const layer of Object.values(layers)) layer.changed();
    },
    show(layer: Layer, visible: boolean) { layers[layer].setVisible(visible); },
    drawDraft(line: XY[] | null) {
      draft.clear();
      if (!line) return;
      draft.addFeature(new Feature(new LineString(line)));
      draft.addFeatures(line.slice(1, -1).map((vertex) => new Feature(new Point(vertex))));
    },
  };
}
