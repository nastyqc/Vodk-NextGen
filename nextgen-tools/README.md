# NEXGEN V2 — outils de finalisation
Build-Nexgen.ps1 compile uniquement le moteur, dans deux arbres Cargo distincts. Prérequis officiels : Rust épinglé, MSVC x64, Windows SDK, DXC. Ne déploie rien, ne modifie pas gt6 et ne remplace pas V1. Les runtimes et shaders compilés devront être assemblés avant exécution.
Collect-Nexgen.ps1 échantillonne un PID existant, RAM système, CPU processus et métriques globales NVIDIA. Il ne mesure pas les FPS, les passes GPU ni ne capture Tracy automatiquement. Il ne restaure donc pas le DeepProfiler historique complet. Les scripts PowerShell ne sont pas exécutés ici.

Extract-FrameReports.py LOG CSV : extrait les statistiques périodiques, exige Python 3, refuse d’écraser un CSV existant. Ne fournit pas de données par image.

Compare-FrameReports.py BASE.csv CANDIDAT.csv [--skip N] [--count N] : compare les médianes de rapports; sélectionner des scènes et paramètres identiques, sans FG. Sortie JSON. Ne remplace pas Tracy.

Assemble-Nexgen.ps1: Assemblage moteur seul Release/Tracy dans un dossier neuf; vérifie shaders et métadonnées; téléchargement optionnel via script officiel. Aucun launcher, aucun MFG par défaut. Script non testé sous Windows.

Capture-NexgenTracy.ps1: Capture locale Tracy à partir d’un exécutable fourni par utilisateur et compatible. Lancement du jeu séparé; pas de capture automatique complète ni export CSV. Script non testé sous Windows.

Run-Nexgen.py (Python 3.11+) : lance le moteur assemblé, collecte le matériel et les logs, capture Tracy optionnelle. Dossiers data/cache existants et distincts; aucun jeu copié. Fermer le jeu normalement. --help pour les options. Ne remplace pas intégralement DeepProfiler.

Verify-Nexgen.py DOSSIER (Python 3.11+) : vérifie le manifeste local SHA256SUMS.txt, détecte les fichiers manquants, altérés, non listés et chemins invalides. Ne certifie pas la provenance.

V2.26 : Thin LTO officiel par defaut et 4 jobs Cargo pour limiter la pression RAM pendant la compilation. Fat LTO reste optionnel (-Lto fat). -Jobs 1..12. Aucun changement au nombre de workers en jeu.
