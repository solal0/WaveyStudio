-- A start menu, then a HUD with the player's coins. Built here in code so
-- it is easy to read and change; it could as well be made in StarterGui.
local Players = game:GetService("Players")
local player = Players.LocalPlayer

local gui = Instance.new("ScreenGui")
gui.Name = "Hud"
gui.ResetOnSpawn = false

-- The menu: a title and a Play button over a dark backdrop.
local menu = Instance.new("Frame")
menu.Name = "Menu"
menu.Size = UDim2.fromScale(1, 1)
menu.BackgroundColor3 = Color3.fromRGB(15, 18, 28)
menu.BackgroundTransparency = 0.25
menu.Parent = gui

local title = Instance.new("TextLabel")
title.Text = "My Game"
title.Size = UDim2.fromOffset(400, 80)
title.Position = UDim2.new(0.5, -200, 0.35, 0)
title.BackgroundTransparency = 1
title.TextColor3 = Color3.new(1, 1, 1)
title.TextScaled = true
title.Parent = menu

local play = Instance.new("TextButton")
play.Text = "Play"
play.Size = UDim2.fromOffset(200, 56)
play.Position = UDim2.new(0.5, -100, 0.55, 0)
play.BackgroundColor3 = Color3.fromRGB(70, 140, 255)
play.TextColor3 = Color3.new(1, 1, 1)
play.TextScaled = true
play.Parent = menu

-- The HUD: the coin count, top left.
local hud = Instance.new("TextLabel")
hud.Name = "Coins"
hud.Visible = false
hud.Size = UDim2.fromOffset(180, 40)
hud.Position = UDim2.fromOffset(16, 16)
hud.BackgroundColor3 = Color3.fromRGB(15, 18, 28)
hud.BackgroundTransparency = 0.3
hud.TextColor3 = Color3.fromRGB(255, 210, 60)
hud.TextScaled = true
hud.Text = "Coins: 0"
hud.Parent = gui

gui.Parent = player:WaitForChild("PlayerGui")

play.Activated:Connect(function()
	menu.Visible = false
	hud.Visible = true
end)

local coins = player:WaitForChild("leaderstats"):WaitForChild("Coins")
local function show()
	hud.Text = `Coins: {coins.Value}`
end
coins.Changed:Connect(show)
show()
