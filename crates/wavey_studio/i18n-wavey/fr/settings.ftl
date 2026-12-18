# Settings pages Wavey adds or reshapes.

# Settings › Account: what is left once Roblox sign-in and keys are gone.
wavey-settings-network = Réseau

# Paramètres › Compte › Compte Roblox (D-27)
wavey-account-section = Compte Roblox
wavey-account-roblox = Clé Open Cloud
wavey-account-key-placeholder = Collez votre clé API
wavey-account-connect = Connecter
wavey-account-disconnect = Déconnecter
wavey-account-describe = Permet à Wavey de télécharger des ressources non publiques que votre compte peut utiliser. Créez une clé sur create.roblox.com › Open Cloud › API Keys avec la permission Legacy Assets "legacy-asset:manage".
wavey-account-checking = Vérification de la clé auprès de Roblox…
wavey-account-failed = Roblox a refusé la clé : { $error }
wavey-account-connected = Connecté. Les assets privés sont téléchargés avec votre clé.
wavey-account-connected-as = Connecté en tant qu’utilisateur { $user } (clé « { $key } »). Les assets privés sont téléchargés avec elle.
wavey-account-connected-key = Connecté avec la clé « { $key } ». Les assets privés sont téléchargés avec elle.
wavey-account-no-scope = Cette clé n’a pas « legacy-asset:manage » : Roblox ne livrera pas d’assets avec elle.

# La question du premier lancement (`src/roblox_consent.rs`) et son réglage.
wavey-roblox-content-title = Télécharger le contenu de Roblox ?
wavey-roblox-content-body = Dites oui et Wavey télécharge le contenu Roblox qu’utilisent ses modèles et le jeu (ciel, matériaux, animations et sons du personnage), puis récupère une ressource Roblox par ID quand une place en utilise une ou que vous le demandez, selon les conditions d’utilisation de Roblox.
wavey-roblox-content-later = Pas maintenant : les places affichent les remplaçants de Wavey (un ciel uni, des polices intégrées, des pièces grises, du silence). Activez les téléchargements quand vous voulez dans Paramètres › Compte.
wavey-roblox-content-yes = Télécharger depuis Roblox
wavey-roblox-content-no = Plus tard
wavey-roblox-content-setting = Autoriser les téléchargements Roblox
wavey-roblox-content-describe = Permet à Wavey de télécharger des ressources Roblox : par ID quand une place en utilise une, et quand vous le demandez (Télécharger ci-dessous, Depuis Roblox…). Désactivé, les places affichent les remplaçants de Wavey.
wavey-dev-tools-setting = Outils de développement en ligne
wavey-dev-tools-describe = Permet à Wally de télécharger des paquets et à l’éditeur de scripts de télécharger les définitions de l’API Luau.
wavey-roblox-defaults-setting = Contenu Roblox par défaut
wavey-roblox-defaults-describe = Le ciel, les matériaux, les animations et les sons du personnage qu’utilisent les modèles de Wavey et le jeu.
wavey-roblox-defaults-download = Télécharger
wavey-roblox-defaults-running = Téléchargement…
wavey-roblox-defaults-done = { $kept } fichiers sur cet ordinateur, { $failed } n’ont pas pu être téléchargés.
wavey-roblox-downloads-off = Activez d’abord Autoriser les téléchargements Roblox.
wavey-updates-setting = Rechercher les mises à jour
wavey-updates-describe = Cherche une version plus récente de Wavey Studio dans ses publications GitHub.
