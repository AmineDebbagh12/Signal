# SIGnal

SIGnal est un système d’information géographique destiné à décrire les réseaux électriques. La V1 doit permettre à plusieurs utilisateurs de cartographier un secteur pilote, de consulter et d’éditer ses ouvrages, de suivre leurs raccordements et de comparer le réseau actuel à deux scénarios d’évolution.

## Architecture cible et compatibilité Windows

SIGnal sera livré sous la forme de deux logiciels.

- **Serveur SIGnal.** Un programme Rust lancé sur une machine hôte, qui gère les connexions des clients, les droits, les règles électriques et les révisions. Il s’appuie sur PostgreSQL/PostGIS pour le stockage spatial et les requêtes SQL. Le service applicatif est joignable sur le réseau interne ou via un transfert de port si nécessaire. Le développement peut se faire sous Ubuntu et le serveur peut tourner sous Linux.
- **Client SIGnal.** Une application de bureau installable sous Windows, avec Rust comme base privilégiée. L’utilisateur configure l’adresse du serveur et s’identifie depuis le logiciel. Le client interroge le serveur, affiche la carte, les fiches et les schémas internes, et permet aux éditeurs de préparer des modifications dans une copie de travail locale. Windows est également obligatoire pour les éventuels utilitaires livrés aux utilisateurs.

## Accès SQL et intégrations

- **Dans le client Windows.** Un éditeur de requêtes permet aux utilisateurs habilités d’écrire leur propre SQL de lecture et d’en consulter les résultats. Les requêtes usuelles de la carte et des fiches peuvent rester intégrées au logiciel.
- **Depuis une application externe.** Un outil SQL, un script ou une application métier peut se connecter à l’interface PostgreSQL avec son propre compte. L’accès est disponible indépendamment du client SIGnal.
- **Données d’intégration.** Des vues documentées exposent les données selon les droits accordés. Elles fournissent des identifiants stables pour les jointures, les géométries PostGIS en Lambert‑93 et, pour les données versionnées, le scénario et la révision. Une intégration peut cibler la révision publiée courante ou une révision publiée précise pour reproduire ses résultats.
- **Droits et modifications.** PostgreSQL applique les droits de lecture des comptes sur les vues et les jeux de données autorisés. Le client et les applications externes ont un accès SQL en lecture seule aux données SIGnal. Les changements du réseau passent par la soumission d’une révision au service SIGnal, qui valide l’ensemble du lot avant de l’accepter. [Privilèges PostgreSQL](https://www.postgresql.org/docs/current/ddl-priv.html)

### Installer les vues SQL du pilote

Depuis la racine du dépôt, après avoir chargé `signal_pilot`, installez les vues avec un administrateur PostgreSQL. L’exemple utilise le compte système `postgres` sur Ubuntu.

```sh
sudo -u postgres psql -X -v ON_ERROR_STOP=1 -d signal_pilot < sql/003_read_access.sql
```

Dans PostgreSQL, créez un compte dédié par intégration et attribuez-lui le rôle `signal_sql_reader`. Le rôle `signal_sql_prm_reader` donne aussi accès aux références PRM et reprend les droits de lecture du pilote. Configurez le mode de connexion du compte selon l’hébergement. Pour une authentification par mot de passe avec `psql`, la commande interactive `\password signal_integration` définit le mot de passe du compte de l’exemple.

```sql
CREATE ROLE signal_integration LOGIN;
GRANT signal_sql_reader TO signal_integration;
```

Le schéma `signal_read` expose les vues suivantes.

| Vue | Données |
| --- | --- |
| `assets` | Ouvrages, noms, types, parents et états des interrupteurs. |
| `nodes` | Nœuds, niveau de tension, périmètre interne éventuel et géométrie des nœuds extérieurs. |
| `terminals` | Raccordement de chaque borne à un nœud. |
| `spans` | Tronçons extérieurs et leurs tracés PostGIS. |
| `asset_points` | Ouvrages ponctuels extérieurs, localisés sur leur première borne. |
| `prm` | Références PRM renseignées, avec un droit de lecture distinct. |

```sql
SELECT id, name, round(ST_Length(geom)::numeric, 1) AS longueur_m
FROM signal_read.spans
WHERE kind = 'troncon_hta_souterrain'
ORDER BY id;
```

Les géométries sont en Lambert‑93 (`EPSG:2154`). Les vues du pilote reflètent les données présentes en base. L’accès par scénario et par révision publiée sera ajouté au jalon 4.

## Client de bureau du jalon 3

Le client Rust est un exécutable distinct. Il récupère une copie du réseau pilote, affiche les couches et les schémas internes, et conserve les éditions sur le poste. Pour cet incrément, la référence affichée dans le client est une empreinte du réseau récupéré. L’identifiant d’une révision publiée, la soumission et les conflits seront gérés au jalon 4.

### Lancer le serveur du client sur Ubuntu

Depuis la racine du dépôt, avec PostgreSQL démarré et le pilote chargé, lancez le service de lecture du client.

```sh
export SIGNAL_DATABASE_URL="host=/var/run/postgresql dbname=signal_pilot user=$(id -un)"
cargo run -- serve-client
```

Sur le poste Ubuntu, un second terminal peut lancer l’exécutable avec `cargo run --features desktop --bin signal-client`. Le service de développement écoute sur `127.0.0.1:3000` et fournit l’instantané du secteur fictif. À ce stade, utilisez-le en local ou via SSH pour le pilote. L’authentification et les restrictions de lecture du service applicatif font partie du déploiement avec les profils. Les droits de la console SQL sont déjà appliqués par PostgreSQL.

### Lancer le client sous Windows

Le binaire Windows s’appelle `signal-client.exe`. Pour le construire sur Windows avec Rust et la chaîne de compilation C++ de Visual Studio, lancez `cargo build --release --features desktop --bin signal-client` depuis le dépôt. L’exécutable se trouve dans `target\release\`. Il peut être lancé directement.

Si le serveur et PostgreSQL tournent sur une autre machine, ouvrez un tunnel SSH depuis PowerShell et gardez-le actif tant que vous utilisez les connexions.

```powershell
ssh -N -L 3000:127.0.0.1:3000 -L 15432:127.0.0.1:5432 utilisateur@hote-ubuntu
```

Dans **Réseau**, indiquez `http://127.0.0.1:3000` et cliquez sur **Récupérer le réseau**. Pour retrouver les modifications après fermeture, le client enregistre sa copie de travail dans `%LOCALAPPDATA%\SIGnal\draft.json` sous Windows, ou dans `~/.local/share/signal/draft.json` sous Linux avec le dossier de données par défaut.

- Sélectionnez `hta-01` pour ajouter ou retirer un sommet intermédiaire sur la carte.
- Sélectionnez `point-house-1` pour modifier le nœud d’une borne. Le client vérifie le niveau de tension et le périmètre de raccordement.
- Sélectionnez `poste-1` et ouvrez le schéma interne pour sélectionner et déplacer un composant.
- Dans **Console SQL**, utilisez le compte d’intégration créé plus haut, la base `signal_pilot` et le port local `15432` si vous utilisez le tunnel de l’exemple, ou `5432` sur l’hôte de PostgreSQL. Exécutez une requête `SELECT` de votre choix. La console affiche jusqu’à 500 lignes et utilise une transaction en lecture seule.

Les modifications appliquées depuis la carte ou une fiche restent dans la copie locale. Une requête SQL interroge les données du serveur et reflète donc le pilote partagé.

## Ouvrages et couches de la V1

| Domaine | Périmètre de la V1 |
| --- | --- |
| Réseau extérieur HTA | Postes sources représentés avec leurs départs HTA, tronçons aériens et souterrains, postes HTA/BT, interrupteurs aériens, armoires de coupure et boîtes de jonction souterraines. |
| Réseau extérieur BT | Tronçons aériens et souterrains, émergences BT, points de raccordement, références PRM lorsqu’elles sont connues et entrées de colonnes montantes d’immeubles. |
| Connexions | Bornes électriques et nœuds de connexion capables de relier plusieurs bornes, notamment pour les dérivations. |
| Intérieur d’un poste HTA/BT | Schéma éditable avec tableau HTA, interrupteurs internes, transformateur HTA/BT et tableau BT. |
| Intérieur d’une colonne montante | Schéma éditable avec son entrée et ses dérivations. |
| Événements réseau | Incidents et coupures pour travaux, avec leurs dates et les ouvrages concernés. |
| Couches de contexte | Zones boisées et inondables consultables sous forme de polygones, avec leur source. |

Le catalogue pourra ensuite accueillir les postes de répartition, les autotransformateurs, les postes clients HTA, les raccordements plus complexes et les supports avec leurs technologies, par exemple les voûtes et les œillets. Les schémas détaillés des postes sources et de répartition pourront inclure des rames HTB, des demi-rames HTA, des transformateurs HTB/HTA et HTA/HTA et des condensateurs phase-terre. La description détaillée des charges clients, la gestion opérationnelle des incidents et l’analyse de l’exposition aux zones de risque font également partie des évolutions envisagées.

## Carte et connectivité électrique

- **Géométrie.** Les ouvrages géolocalisés sont stockés en Lambert‑93, avec des coordonnées X/Y en mètres et `EPSG:2154` comme convention initiale du pilote en France métropolitaine. Le système de coordonnées déclaré à l’import est conservé dans les métadonnées. L’utilisateur peut afficher et filtrer les couches, consulter les fiches et modifier les tracés selon ses droits.
- **Topologie.** Les ouvrages ont des identifiants stables. Les ouvrages raccordables exposent des bornes reliées par des nœuds de connexion. Un même nœud peut relier plusieurs bornes, ce qui couvre le besoin exprimé par le terme « hypernode ». Une intersection de tracés ne crée aucune connexion électrique à elle seule.
- **Schémas internes.** Le schéma d’un poste ou d’une colonne montante dispose de sa propre disposition graphique. Ses bornes d’entrée et de sortie le raccordent au réseau extérieur par le même modèle de connexion.
- **Parcours réseau.** Depuis un point de raccordement BT, l’utilisateur peut remonter vers le poste source en traversant le tableau BT, le transformateur et les ouvrages HTA en fonction des connexions et de l’état ouvert ou fermé déclaré des interrupteurs dans le scénario consulté.
- **Évolution du catalogue.** Les relations électriques et les attributs essentiels sont structurés en SQL. Des attributs complémentaires validés par type d’ouvrage permettent d’ajouter des caractéristiques au fil du projet.

## Scénarios et historique

Le cycle de travail reprend les opérations utiles de Git et les applique aux objets du SIG.

1. **Récupérer une révision.** Le client charge le scénario choisi et mémorise l’identifiant de la révision de départ.
2. **Modifier et comparer.** L’éditeur prépare ses changements localement. Il peut les enregistrer en brouillon, reprendre son travail et consulter les écarts par ouvrage, tracé et raccordement.
3. **Soumettre.** L’éditeur transmet explicitement un lot de changements avec un commentaire et sa révision de départ. Le serveur authentifie la demande, applique les droits et contrôle la cohérence du lot. Si la base a évolué, il signale les conflits à résoudre avant de finaliser la soumission.
4. **Publier.** Un utilisateur habilité publie la révision retenue dans le scénario cible. L’historique conserve l’auteur, la date et les changements de chaque révision publiée.

| Scénario | Fonctionnement |
| --- | --- |
| **Réseau actuel** | Réseau de référence publié. L’éditeur prépare ses modifications dans un brouillon qu’un utilisateur habilité peut publier. |
| **Raccordements en file d’attente** | Scénario rattaché à une révision précise du réseau actuel. Il porte les ajouts, modifications et retraits liés aux projets en attente. |
| **Projection à dix ans** | Scénario de planification rattaché à une révision identifiée, avec une année cible explicite. |

L’utilisateur peut passer d’un scénario à l’autre et afficher leurs écarts. Quand le réseau actuel évolue, le recalage d’un scénario sur une nouvelle révision est une action explicite. Les ouvrages modifiés à la fois dans le scénario et dans le réseau de référence sont signalés pour résolution. Lorsqu’un raccordement est réalisé, ses modifications peuvent être reprises dans un brouillon du réseau actuel avant publication. Chaque publication crée une révision consultable avec son auteur et sa date.

## Hébergement, accès et sauvegardes

- **Hébergement.** Le client communique avec le service SIGnal sur un canal chiffré. Le port du service peut être transféré selon la configuration de l’hôte. Les connexions SQL sont réservées aux utilisateurs et aux applications autorisés, sur le réseau privé ou par accès distant sécurisé.
- **Profils.** Le lecteur consulte les données autorisées. L’éditeur peut aussi modifier les brouillons et les jeux de données pour lesquels il dispose du droit d’écriture. Le publieur peut publier les révisions. L’administrateur gère les profils et les autorisations.
- **Accès par jeu de données.** Un profil peut consulter les tronçons et les postes avec un accès restreint aux PRM ou aux incidents. L’API applique les mêmes droits aux cartes, aux fiches, aux recherches et aux parcours réseau. Les accès SQL autorisés peuvent être limités par table ou par vue.
- **Sauvegardes.** La sauvegarde est automatisée, chiffrée et conservée hors du serveur. Une restauration est testée sur une instance distincte. Les révisions conservent les états métier publiés. Les sauvegardes permettent de rétablir le service et ses données après une panne.

## Jalons de livraison

| Jalon | Livrable et critère de validation |
| --- | --- |
| **1. Cadrer le secteur pilote** | Décrire un réseau fictif ou autorisé, ouvrage par ouvrage et borne par borne. Le jeu comprend un départ HTA, deux postes HTA/BT, une dérivation BT, une colonne montante et quelques points de raccordement. Fixer les attributs obligatoires et les règles de raccordement du pilote. |
| **2. Valider le modèle SQL et électrique** | Charger le pilote dans PostGIS et parcourir le réseau d’un point BT au poste source. Vérifier la traversée du transformateur, l’effet d’un interrupteur ouvert et l’indépendance de deux tronçons qui se croisent sans connexion déclarée. |
| **3. Livrer le client Windows, la carte et l’édition locale** | Installer le logiciel sur Windows, se connecter au serveur Rust, récupérer une révision du pilote, filtrer les couches et consulter les fiches. Modifier localement un tracé, un raccordement et un schéma interne, puis fermer et rouvrir le brouillon en retrouvant les changements. Exécuter une requête SQL de son choix sur les vues du pilote depuis le logiciel et depuis un outil externe. Ce jalon reste ouvert après la V0.2.2. |
| **4. Livrer les révisions partagées et les scénarios** | Comparer et soumettre un lot de modifications depuis le client, valider les droits et la cohérence du lot côté serveur, examiner les conflits, publier et consulter l’historique. Créer les deux scénarios d’évolution, reprendre un raccordement réalisé dans le réseau actuel et interroger une révision publiée précise via les vues SQL. |
| **5. Déployer et recetter** | Vérifier les droits sur le serveur depuis le client Windows et une application externe. Confirmer qu’un compte SQL peut lire ses données autorisées et que PostgreSQL refuse une écriture ou l’accès à un jeu interdit. Restaurer une sauvegarde sur une instance distincte et rejouer depuis Windows le parcours complet jusqu’à la publication. Vérifier sous Windows chaque utilitaire utilisateur livré. |

## Secteur pilote du jalon 1

Le secteur des Tilleuls est fictif. Il comprend un départ HTA qui dessert deux postes HTA/BT, un réseau BT avec dérivation, une colonne montante à deux logements et quatre points de raccordement. Les références PRM du jeu sont fictives.

- [Nœuds du pilote](data/pilot/nodes.tsv). L’identifiant et le niveau de tension HTA ou BT sont obligatoires. Un nœud extérieur a deux coordonnées Lambert‑93. Un nœud interne indique le poste ou la colonne auquel il appartient.
- [Ouvrages et bornes du pilote](data/pilot/assets.tsv). Chaque ouvrage a un identifiant, un type, un nom et les bornes requises par son type. Chaque borne indique le nœud auquel elle est raccordée. Le parent est obligatoire pour les composants internes. L’état est obligatoire pour les interrupteurs. La référence PRM est facultative pour les points de raccordement. Les champs facultatifs sans valeur sont marqués par `-`.

Le raccordement se fait sur un identifiant de nœud commun, avec un niveau de tension compatible pour chaque borne. Les bornes d’un ouvrage intérieur utilisent les nœuds de son schéma ou les nœuds d’interface déclarés par son parent. Les postes et la colonne délimitent leurs schémas. Le passage HTA/BT est représenté par le transformateur à l’intérieur de chaque poste. Les tronçons extérieurs du pilote sont des segments droits entre les coordonnées de leurs deux nœuds.

### Cas de recette pour le jalon 2

| Cas | Résultat attendu |
| --- | --- |
| Remonter depuis `point-flat-1` | Le chemin passe par la colonne, le transformateur `p1-transformer` et le départ HTA jusqu’à `source-1`. |
| Remonter depuis `point-house-2` | Le chemin s’arrête à `switch-1` dans son état initial ouvert. Avec l’interrupteur fermé, il atteint `source-1` en passant par `p2-transformer`. |
| Croiser `hta-01` et `hta-04` | Les deux segments se croisent en carte sans nœud partagé à l’intersection. |

### Vérifier le jeu de données

```sh
cargo run -- check-pilot
```

La commande Rust valide la structure des fichiers, l’unicité des identifiants, les bornes, la compatibilité de tension et les limites entre les schémas internes et le réseau extérieur. Elle renvoie un code de sortie d’erreur en cas de données invalides.

## V0.2 — charger et parcourir le pilote

Les commandes Cargo s’exécutent depuis le dossier `Signal`, qui contient `Cargo.toml` et ce README. Pour un dépôt cloné dans `~/Documents/code/test/Signal`, utilisez `cd ~/Documents/code/test/Signal`.

### Première installation sur Ubuntu 26.04

Installez PostgreSQL 18, son client et PostGIS. Le paquet `postgresql-client-common` peut fournir la commande `createdb` alors que le client d’une version précise reste à installer. [Documentation PostgreSQL pour Ubuntu](https://www.postgresql.org/download/linux/ubuntu/) · [Installation de PostGIS](https://postgis.net/documentation/getting_started/install_ubuntu/)

```sh
sudo apt update
sudo apt install postgresql-18 postgresql-client-18 postgresql-18-postgis-3
pg_lsclusters
```

La configuration standard affiche un cluster `18 main` avec le statut `online`. S’il est indiqué `down`, démarrez-le avec `sudo pg_ctlcluster 18 main start`. Si la liste est vide après installation, créez le cluster par défaut avec `sudo pg_createcluster 18 main --start`.

Sur une installation neuve, créez le rôle qui correspond à votre compte Ubuntu, puis la base et son extension. Si le rôle existe déjà, passez directement à `createdb`. Si la base pilote existe déjà et vous appartient, passez directement à la commande `psql`.

```sh
sudo -u postgres createuser "$(id -un)"
sudo -u postgres createdb --owner="$(id -un)" signal_pilot
sudo -u postgres psql -d signal_pilot -c 'CREATE EXTENSION IF NOT EXISTS postgis;'
```

### Charger les données et exécuter la recette

```sh
export SIGNAL_DATABASE_URL="host=/var/run/postgresql dbname=signal_pilot user=$(id -un)"
cargo run -- load-pilot
cargo run -- verify-pilot
```

Cet exemple Ubuntu utilise le socket Unix local et suppose que le rôle PostgreSQL correspond à l’utilisateur système. Le client de développement de la V0.2 utilise une connexion sans TLS. Le chargement applique le [schéma SQL](sql/001_network.sql) et importe les ouvrages, les nœuds et les bornes dans une transaction. Il s’arrête si le schéma `signal` contient déjà des données.

Les nœuds extérieurs sont enregistrés comme points PostGIS en `EPSG:2154`. La vue `signal.span` expose les tronçons extérieurs sous forme de lignes dans le même système de coordonnées. La connectivité est calculée à partir des bornes et des nœuds stockés.

```sh
cargo run -- trace point-flat-1
cargo run -- trace point-house-2
cargo run -- trace point-house-2 --close switch-1
```

La commande affiche un chemin vers un poste source ou signale l’absence de chemin et les interrupteurs ouverts en limite du parcours. L’option `--close` simule une fermeture pour le calcul et laisse l’état en base intact. `verify-pilot` rejoue les cas de recette du jalon 2 sur les données chargées et vérifie avec PostGIS que les deux tronçons se croisent sans borne sur un nœud commun.

## V0.2.2 — prototype de carte et d’édition

Cette version intermédiaire sert à valider la représentation du réseau et les interactions d’édition sur le pilote. Le livrable du jalon 3 est le client de bureau Windows décrit plus haut.

Réutilisez la base `signal_pilot` chargée à la V0.2. Sur Ubuntu 26.04, `sudo apt install nodejs npm` fournit les outils de compilation de l’interface. Node.js 22.12 ou ultérieur est requis dans la série 22.

Depuis la racine du dépôt, compilez l’interface et démarrez SIGnal.

```sh
npm ci --prefix web
npm run build --prefix web
export SIGNAL_DATABASE_URL="host=/var/run/postgresql dbname=signal_pilot user=$(id -un)"
cargo run -- serve
```

Ouvrez [SIGnal sur le port 3000](http://127.0.0.1:3000). Au démarrage, le serveur applique la [migration de l’éditeur](sql/002_editor.sql) et conserve les ouvrages déjà chargés. Le rôle qui lance le serveur doit pouvoir créer les tables de l’éditeur dans le schéma `signal` et remplacer la vue `signal.span`. Arrêtez le serveur avec Ctrl+C.

- **Consulter la carte.** Activez les couches HTA, BT, ouvrages ou nœuds. Sélectionnez un ouvrage sur la carte ou recherchez-le par nom, identifiant ou PRM.
- **Modifier un tracé.** Sélectionnez `hta-01`, cliquez sur **Modifier le tracé**, puis ajoutez ou retirez des sommets intermédiaires et enregistrez. Les extrémités suivent les nœuds raccordés.
- **Modifier un raccordement.** Choisissez un nœud dans la section **Raccordements**, puis cliquez sur **Appliquer**. Le serveur vérifie notamment la tension du nœud et son appartenance au réseau extérieur, au schéma interne ou à son interface.
- **Éditer un schéma.** Depuis `poste-1`, ouvrez le schéma interne et choisissez un composant. Sa fiche permet de modifier ses propriétés, ses raccordements et sa position. Le schéma de `column-1` fonctionne de la même façon.

Les modifications sont enregistrées directement en base. Pour conserver la recette V0.2 d’origine, utilisez une base pilote distincte pour vos essais d’édition ou restaurez les valeurs après l’essai.

### Essai du prototype depuis Windows

L’interface s’ouvre dans un navigateur récent comme Edge ou Chrome. Rust, Node.js et PostgreSQL sont utilisés côté développement ou serveur. Sur un poste Windows distinct, si SSH est déjà accessible sur l’hôte Ubuntu, ouvrez un tunnel depuis PowerShell et gardez-le actif pendant l’essai.

```powershell
ssh -N -L 3000:127.0.0.1:3000 utilisateur@hote-ubuntu
```

Ouvrez ensuite [SIGnal sur le port 3000](http://127.0.0.1:3000) dans le navigateur Windows. Remplacez `utilisateur@hote-ubuntu` par votre compte et l’adresse de l’hôte. Le serveur de développement écoute sur `127.0.0.1`.
