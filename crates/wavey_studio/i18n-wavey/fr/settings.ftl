# Settings pages Wavey adds or reshapes.

# Settings › Account: what is left once Roblox sign-in and keys are gone.
wavey-settings-network = Réseau

# Paramètres › Compte › Compte Roblox (D-27)
wavey-account-section = Compte Roblox
wavey-account-roblox = Clé Open Cloud
wavey-account-key-placeholder = Collez votre clé API
wavey-account-connect = Connecter
wavey-account-disconnect = Déconnecter
wavey-account-describe = Permet à Wavey de télécharger les assets non publics que votre compte peut utiliser. Créez une clé sur create.roblox.com › Open Cloud › API Keys avec la permission Legacy Assets « legacy-asset:manage ». Elle est gardée dans le Gestionnaire d’identification Windows, jamais dans un fichier.
wavey-account-checking = Vérification de la clé auprès de Roblox…
wavey-account-failed = Roblox a refusé la clé : { $error }
wavey-account-connected = Connecté. Les assets privés sont téléchargés avec votre clé.
wavey-account-connected-as = Connecté en tant qu’utilisateur { $user } (clé « { $key } »). Les assets privés sont téléchargés avec elle.
wavey-account-connected-key = Connecté avec la clé « { $key } ». Les assets privés sont téléchargés avec elle.
wavey-account-no-scope = Cette clé n’a pas « legacy-asset:manage » : Roblox ne livrera pas d’assets avec elle.

# La question du premier lancement (`src/roblox_consent.rs`) et son réglage.
wavey-roblox-content-title = Télécharger le contenu de Roblox ?
wavey-roblox-content-body = Wavey n’inclut aucun fichier de Roblox. Si vous acceptez, Wavey télécharge maintenant le contenu Roblox qu’utilisent ses modèles et le mode Jouer (ciel, matériaux, animations et sons des personnages), puis ne récupère une ressource Roblox par son ID que quand une place l’utilise ou que vous le demandez. Tout reste sur cet ordinateur. C’est vous qui le téléchargez, selon les conditions d’utilisation de Roblox.
wavey-roblox-content-later = Plus tard : Wavey ne contacte jamais Roblox et utilise ses propres remplaçants (un ciel uni, des polices fournies, des pièces grises, le silence). Vous pouvez activer les téléchargements à tout moment dans Paramètres › Compte.
wavey-roblox-content-yes = Télécharger depuis Roblox
wavey-roblox-content-no = Plus tard
wavey-roblox-content-setting = Autoriser les téléchargements Roblox
wavey-roblox-content-describe = Permet à Wavey de récupérer une ressource Roblox par son ID quand une place l’utilise, et de télécharger du contenu Roblox quand vous le demandez (le bouton Télécharger ci-dessous, l’import d’un ID). Ce qui est téléchargé reste sur cet ordinateur. Désactivé, Wavey ne contacte jamais Roblox et les places affichent les remplaçants de Wavey.
wavey-dev-tools-setting = Outils de développement en ligne
wavey-dev-tools-describe = Permet à Wally de télécharger des paquets et à l’éditeur de script de télécharger les définitions de l’API Luau, depuis GitHub et le registre Wally. Rien de Roblox.
wavey-roblox-defaults-setting = Contenu Roblox par défaut
wavey-roblox-defaults-describe = Chaque fichier Roblox qu’utilisent les modèles de Wavey et le mode Jouer : le ciel, les matériaux, les animations et les sons des personnages. Les fichiers déjà présents sont ignorés.
wavey-roblox-defaults-download = Télécharger
wavey-roblox-defaults-running = Téléchargement…
wavey-roblox-defaults-done = { $kept } fichiers sur cet ordinateur, { $failed } n’ont pas pu être téléchargés.
wavey-roblox-downloads-off = Activez d’abord Autoriser les téléchargements Roblox.
wavey-updates-setting = Rechercher les mises à jour
wavey-updates-describe = Demande aux versions GitHub de Wavey s’il existe un Wavey Studio plus récent. Rien d’autre n’est envoyé.
