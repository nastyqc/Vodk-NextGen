NEXGEN V2.36 — prototype de benchmark automatique
Crédit: worldsmith by worldsmithh and contributors, GPL-3.0-or-later; voir third-party/worldsmithtrainervi/NOTICE.md et LICENSE.
Option 12 puis 10: charge le parcours JSON, lance le moteur, attend le trainer, envoie chaque position, attend l'accusé de réception, stabilise et mesure les rapports périodiques.
Configurer: désactiver cinématique et Tracy, météo/heure recorded, trafic normal. Caméra et environnement non restaurés.
BLOCAGE: 328 valeurs sont masquées dans private.tsv du dépôt public. Le build du trainer est volontairement bloqué par Build-WorldSmith.py. Il faut les sources complètes autorisées ou une DLL compatible avec ce protocole fournie par le développeur. La DLL officielle non modifiée ne répond pas au protocole.
Tester Python: py_compile, simulation de handshake positive, rejet de coordonnées NaN. Aucun test Rust/Windows ni téléportation réelle. Pas d'installateur, pas de build compilé.
