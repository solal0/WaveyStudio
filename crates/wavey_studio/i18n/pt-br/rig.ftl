# Auto-rig
rig-source = Auto-rig
rig-no-cages = Este rig não tem cages de corpo, então roupas em camadas não vão se ajustar a ele: { $reason }
rig-cache-part-failed = ao armazenar { $part } em cache: { $error }
rig-cache-upload-failed = ao armazenar o envio em cache: { $error }
rig-pick-prompt = Auto-rig de uma malha
rig-rigging = Criando rig de { $name }…
rig-cut-restored = { $error }. As juntas voltaram ao último rig que permitiu o corte.
rig-no-workspace = O lugar não tem Workspace
rig-rigged-one = Rig de { $name } criado: 15 partes, { $n } triângulo. Ajuste as juntas e depois publique.
rig-rigged-other = Rig de { $name } criado: 15 partes, { $n } triângulos. Ajuste as juntas e depois publique.
rig-rigged-many = Rig de { $name } criado: 15 partes, { $n } de triângulos. Ajuste as juntas e depois publique.

# Publicar
rig-joint-guarded = { $joint } para onde o membro termina: uma junta fica entre as vizinhas e dentro da malha.

# Fontes de modelo
rig-model-read-failed = não foi possível ler { $path }: { $error }
rig-model-already-rigged-one = O modelo já tem rig ({ $n } instância Bone ou Motor6D): o auto-rig aceita um modelo sem rig
rig-model-already-rigged-other = O modelo já tem rig ({ $n } instâncias Bone ou Motor6D): o auto-rig aceita um modelo sem rig
rig-model-already-rigged-many = O modelo já tem rig ({ $n } de instâncias Bone ou Motor6D): o auto-rig aceita um modelo sem rig
rig-model-unions-one = O modelo contém { $n } operação de união, que o auto-rig não consegue ler: converta-a em MeshPart primeiro
rig-model-unions-other = O modelo contém { $n } operações de união, que o auto-rig não consegue ler: converta-as em MeshParts primeiro
rig-model-unions-many = O modelo contém { $n } de operações de união, que o auto-rig não consegue ler: converta-as em MeshParts primeiro
rig-model-empty = O modelo está vazio: não contém partes para criar o rig
rig-model-fetch-failed = Não foi possível obter as malhas do modelo (você está offline?): { $errors }
rig-model-no-geometry = O modelo não tem geometria visível para criar o rig
rig-model-mixed-texture = As partes do modelo não compartilham a mesma textura, então o rig sai sem ela
rig-model-mixed-surface = As partes do modelo não compartilham o mesmo SurfaceAppearance, então o rig sai sem ele
rig-model-mixed-colour = As partes do modelo não compartilham a mesma cor, então o rig sai sem ela
