# Settings › Beta features: one name and description per feature
beta-luau-exports-name = Exports Luau et requires cycliques
beta-luau-exports-describe = export local, export const et export function dans un ModuleScript, comme dans la bêta de Studio du même nom : le module renvoie une table de ce qu’il exporte, et deux modules qui exportent peuvent se require l’un l’autre. Y mêler export et un return de premier niveau est aussi une erreur de compilation.
beta-orthographic-name = Caméra orthographique
beta-orthographic-describe = La vue 3D suit les propriétés ProjectionType, OrthographicSize et OrthographicMode de la caméra de l’emplacement, comme dans la bêta de Studio du même nom : réglez workspace.CurrentCamera.ProjectionType sur Orthographic et la vue devient plate à cette taille, et le zoom réécrit la taille.
beta-camera-controls-name = Nouvelles commandes de caméra de Studio
beta-camera-controls-describe = La caméra d’édition vole comme dans la bêta de Studio du même nom : modes Adaptive, FPS et Orbit sous le View Selector, vitesse de vol qui suit la distance de mise au point, zoom à la molette vers le curseur, Alt + glisser avec le bouton droit pour avancer ou reculer, et un Focus qui s’approche en douceur et cadre la sélection à 70 % de la vue.
beta-draggers-name = Manipulateurs nouvelle génération
beta-draggers-describe = Des poignées de déplacement et de rotation à l’image de la bêta de Studio du même nom : ses couleurs, des poignées plus petites et plus fines, des flèches positives seulement avec un carré pour faire glisser sur chaque plan, et des anneaux dessinés sur leur moitié proche à l’intérieur d’un anneau de vue blanc, avec une boule de commande au centre pour une rotation libre.
beta-ui-particles-name = Particules d’interface
beta-ui-particles-describe = Ajoute ParticleEmitter2D au sélecteur d’insertion de l’Explorateur et au + de l’éditeur d’interface, comme dans la bêta de Studio du même nom. Les particules s’affichent à l’écran, sur le canevas de l’éditeur d’interface et sur les BillboardGuis et SurfaceGuis, que cette option soit activée ou non, et les scripts peuvent appeler Emit et Clear.
beta-ugc-visual-name = Visualisation de la validation UGC
beta-ugc-visual-describe = Cliquez sur un résultat dans la vérification d’objet d’avatar et la vue 3D dessine l’endroit de l’objet qui a échoué, aux couleurs de Studio : les arêtes ouvertes d’un maillage non étanche et les sommets d’une cage dont les UV se sont écartés du modèle de référence. Les autres vérifications n’ont aucun endroit à désigner et ne dessinent rien, comme dans Studio.
beta-alpha-mode-name = Mode alpha de MaterialVariant
beta-alpha-mode-describe = Affiche AlphaMode sur un MaterialVariant et dessine chaque mode comme la bêta de Studio du même nom : Overlay montre la couleur de la pièce là où la texture de couleur est transparente, TintMask ne teinte que là où elle est opaque, et Transparency découpe la surface sous un alpha de moitié. Désactivé, l’alpha est ignoré, comme dans Studio, mais la propriété est tout de même enregistrée.
beta-auto-reimport-name = Réimportation automatique
beta-auto-reimport-describe = La réimportation des modèles 3D importés, comme dans la bêta de Studio du même nom : le menu de l’Explorateur permet de réimporter un modèle depuis son fichier, de choisir le fichier et d’activer la réimportation automatique, qui réimporte à chaque enregistrement du fichier, pour cette session. Chaque réimportation envoie de nouveau le fichier, les maillages reçoivent donc de nouveaux identifiants de ressource.
beta-solid-meshes-name = Modélisation solide sur les maillages
beta-solid-meshes-describe = Union, Intersect et Negate acceptent les MeshParts, comme dans la bêta de Studio du même nom : un maillage découpe selon ses propres triangles, et un maillage non fermé est refusé avec les mots de Studio. Studio crée un MeshPart qui n’est enregistré que comme un bloc et ne peut pas être séparé ; ici, une union est créée, la forme est donc enregistrée et Separate rend le MeshPart. Désactivé, un MeshPart découpe comme son bloc.
beta-if-local-name = Liaisons if local/const
beta-if-local-describe = if local, if const et while local/while const, comme dans la bêta de Studio du même nom : une liaison limitée au bloc, qui ne s’exécute que si sa valeur est évaluée à vrai. Un seul nom et une seule valeur pour l’instant, comme dans Studio. L’analyse de script connaît aussi cette syntaxe.
beta-sample-name = Fonctionnalité d’exemple
beta-sample-describe = Ne contrôle rien. Affichée uniquement quand RBX_STUDIO_BETA_SAMPLE est défini, pour essayer la page.

# Errors
beta-error-no-config-dir = aucun dossier de configuration pour beta.json
