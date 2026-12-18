# Le menu Build (spec §10.9, `src/shell/game_build.rs`).

wavey-menubar-build = Build
wavey-menubar-build-build = Compiler le jeu (test)
wavey-menubar-build-and-run = Compiler et lancer le jeu
wavey-menubar-play-build = Lancer la dernière compilation
wavey-menubar-build-release = Compiler le jeu en .exe…
wavey-menubar-verify-build = Vérifier la dernière compilation
wavey-menubar-open-build-folder = Ouvrir le dossier de compilation
wavey-output-build = Build
wavey-shortcuts-build = Compiler le jeu
wavey-shortcuts-build-and-run = Compiler et lancer
wavey-build-busy = Une compilation est déjà en cours.
wavey-build-not-saved = La scène n’a pas pu être enregistrée, elle n’a donc pas été compilée : { $reason }
wavey-build-started = Compilation ({ $profile })…
wavey-build-stage = Compilation : { $stage }…
wavey-build-failed = La compilation s’est arrêtée à l’étape { $stage }. La dernière bonne compilation reste en place.
wavey-build-done = Compilé dans { $folder } ({ $assets } ressources, { $size }).
wavey-build-archive = Archive créée : { $archive }.
wavey-build-none-yet = Aucune compilation pour l’instant. Compilez d’abord (Ctrl+B).
wavey-build-verified = Le pack de la compilation est intact : { $files } fichiers vérifiés.
wavey-build-verify-failed = Le pack de la compilation est endommagé : { $reason }
wavey-menubar-cancel-build = Annuler la compilation
wavey-build-cancelling = Annulation de la compilation…
wavey-build-cancelled = La compilation a été annulée. La dernière bonne compilation reste en place.
wavey-build-not-running = Aucune compilation n’est en cours.

# Paramètres du jeu › Compilation
wavey-gs-tab-build = Compilation
wavey-gs-tab-build-subtitle = Le nom et l’apparence du jeu compilé. Enregistrés dans le wavey.project.json du projet.
wavey-gs-build-section = Jeu compilé
wavey-gs-build-badge = wavey.project.json
wavey-gs-build-section-line = Utilisé par Fichier › Compiler. Ces réglages ne modifient pas le lieu.
wavey-gs-build-no-project = Ce lieu n’est pas dans un projet Wavey, il n’a donc pas de réglages de compilation. Créez-en un avec Fichier › Nouveau projet, ou ouvrez la scène du projet.
wavey-gs-build-title = Nom du jeu
wavey-gs-build-title-describe = Le titre de la fenêtre du jeu, et le nom de son programme si aucun n’est indiqué plus bas.
wavey-gs-build-exe = Nom du programme
wavey-gs-build-exe-describe = Le nom du .exe, sans .exe. Vide : le nom du jeu.
wavey-gs-build-game-id = Identifiant du jeu
wavey-gs-build-game-id-describe = Nomme le dossier des sauvegardes des joueurs. Laissez-le et la première compilation en choisit un définitif. Ne le changez plus une fois que des amis jouent au jeu.
wavey-gs-build-game-id-bad = Un identifiant ne peut pas être vide ni contenir d’espaces.
wavey-gs-build-version = Version
wavey-gs-build-version-describe = Affichée dans le README de la compilation et le nom de son zip.
wavey-gs-build-publisher = Éditeur
wavey-gs-build-publisher-describe = Qui fait le jeu.
wavey-gs-build-icon = Icône
wavey-gs-build-icon-describe = Un .ico, .png ou .jpg du projet. Vide : l’icône de Wavey.
wavey-gs-build-icon-choose = Choisir…
wavey-gs-build-icon-prompt = Choisissez l’icône du jeu
wavey-gs-build-multiplayer = Multijoueur
wavey-gs-build-multiplayer-describe = Les joueurs peuvent rejoindre la partie des autres. Enregistré dès maintenant ; utilisé quand le multijoueur existera (étape M7).
wavey-gs-build-max-players = Joueurs max.
wavey-gs-build-max-players-describe = Le plus de joueurs dans une partie. Vide : sans limite.
wavey-gs-build-max-players-bad = Un nombre entier, 1 ou plus.
wavey-gs-build-voice = Chat vocal
wavey-gs-build-voice-describe = Les joueurs peuvent se parler. Enregistré dès maintenant ; le chat vocal n’existe pas encore et demandera aux joueurs avant d’utiliser un micro.
wavey-gs-build-saved = Réglages de compilation enregistrés dans wavey.project.json.

wavey-content-picker-empty = Rien de ce type dans le projet ni dans le lieu pour l’instant.
wavey-content-picker-new = Nouveau…

# Gestionnaire d’assets › Projet › Filtre
wavey-assets-filter = Filtrer
wavey-assets-filter-all = Tous les types
wavey-assets-filter-problems = Problèmes seulement
wavey-assets-filter-unused = Inutilisés dans cette scène
wavey-assets-import = Importer…
wavey-assets-open-folder = Ouvrir le dossier
wavey-assets-import-prompt = Importer dans le projet
wavey-gs-build-hide-roblox-ui = Masquer l’interface par défaut de Roblox
wavey-gs-build-hide-roblox-ui-describe = Pas de barre du haut, de chat, de liste des joueurs, de barre de vie, de sac, d’écran de chargement ni de menu Échap, ni leurs touches. CoreGui reste à vous : mettez-y vos propres menus, ou dans PlayerGui.
wavey-gs-build-hide-roblox-assets = Masquer les ressources Roblox
wavey-gs-build-hide-roblox-assets-describe = Le projet n’affiche et n’inclut aucun fichier de Roblox : les ID de ressources ne chargent rien, et le contenu intégré utilise les remplaçants de Wavey. Vos places gardent leurs ID, donc le désactiver les fait revenir. Rouvrez la place pour voir le changement.
wavey-prepublish-rule-roblox-asset = Chaque ressource Roblox qu’utilise la place, une fois chacune. Faire une copie l’importe dans le projet et fait pointer chaque utilisation vers la copie, que vous pouvez ensuite modifier. Retirer vide chaque utilisation.
wavey-prepublish-roblox-copy = Faire une copie
wavey-prepublish-roblox-remove = Retirer
