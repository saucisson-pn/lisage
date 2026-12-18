# Note de conception (itération 3, issue #167) : tour cyclique vs tower instance pattern

Comparaison des deux constructions atteignant le régime O(1) en n pour
l'anneau de philosophes, avant le choix de portage. Validée avec le
code livré sur `feat/saturation-engine`.

| critère | A : tour cyclique auto-référente | B : tower instance pattern (porté) |
| --- | --- | --- |
| objet stocké | l'ensemble atteignable comme structure de taille constante, les marquages sont des chemins bouclant n fois | le module (4 nœuds) + l'arc d'instanciation (masque) + nœud de saturation : 6 nœuds constants ; l'ensemble est compté par plis |
| opérations ensemblistes | natives (union, intersection, appartenance structurelles) | absentes (design #386) : le comptage est par trace circulaire de matrices u128 |
| coût fermeture d'anneau | point dur : pas de niveau le plus bas, il faut un point de rupture | trace circulaire de la matrice de couplage, exponentiation en O(log n) sur 5 cellules |
| risque de soundness | ordonnancement de la saturation bottom-up sur cycle | plis à écrire par forme de réseau, attrapés par les oracles position par position (tests : bijection vs oracle plat à n4..n12) |
| données de travail O(n) | longueur des chemins | masque u64 des positions (limite 63) |
| généralité | topologies régulières avec fermeture | mêmes topologies via le masque d'instanciation |
| intégration aux moteurs itérations 1-2 | native en théorie, non démontrée | le driver bottom-up suppose un ordre acyclique : la saturation sur cycle n'a pas de niveau le plus bas - point ouvert, escaladé |

## Choix retenu

B (tower) est porté d'abord : démontré sur `daily` (spike HSDD,
`crates/bench/src/hsdd.rs`), oracles verts, fixpoint en 2 sweeps. Mesures
livrées (`bench/traces/tower-scalability.jsonl`) : 6 nœuds constants de
n=4 à n=16 (flat : 53 → 269, linéaire), `residual_diversity` = 5 constant,
comptes de marquages strictement égaux à l'oracle plat (56 … 9 634 304),
temps du calcul indépendant de n (~0.05 ms).

A reste la concrétisation du design #386 (hiérarchie d'images closes
stockées) quand une opération ensembliste ou un moteur la demandera. Son
point ouvert est entier : le driver bottom-up de l'itération 1 suppose un
ordre de niveaux acyclique ; un contrôleur cyclique n'a pas de niveau le
plus bas, la saturation y demande un point de rupture ou une stratégie
équivalente. Non résolu ici, escaladé au mainteneur.

## Écarts documentés

- oxidd « grouped » et libsdd hiérarchique (SDD en arbre, attendu
  O(log n)) : non livrés dans cette itération - les witnesses externes
  prennent l'ordre du PNML ; un mode regroupé demande de modifier les
  witnesses C/Rust. La matrice de bench se lit côté lisage
  (flat vs hierarchical) ; le champ `representation` est posé dans la
  trace v2 pour tous les outils (`flat` renseigné, `grouped`/
  `hierarchical` quand le witness les produira).
- Le comptage des marquages tower croît avec n (c'est attendu : la
  représentation est constante, pas le compte) ; `time_ms` du calcul et
  compte sont séparés dans la trace.
