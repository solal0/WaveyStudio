-- Coins to collect: each one adds to the player's Coins and comes back
-- after a few seconds. The HUD (StarterPlayerScripts › Hud) shows the count.
local Players = game:GetService("Players")

local COUNT, RADIUS, RESPAWN = 10, 30, 5

Players.PlayerAdded:Connect(function(player)
	local stats = Instance.new("Folder")
	stats.Name = "leaderstats"
	local coins = Instance.new("IntValue")
	coins.Name = "Coins"
	coins.Parent = stats
	stats.Parent = player
end)

local folder = Instance.new("Folder")
folder.Name = "Coins"
folder.Parent = workspace

for i = 1, COUNT do
	local angle = (i / COUNT) * math.pi * 2
	local coin = Instance.new("Part")
	coin.Name = "Coin"
	coin.Shape = Enum.PartType.Ball
	coin.Size = Vector3.new(2, 2, 2)
	coin.Anchored = true
	coin.CanCollide = false
	coin.Material = Enum.Material.Neon
	coin.Color = Color3.fromRGB(255, 200, 40)
	coin.Position = Vector3.new(math.cos(angle) * RADIUS, 3, math.sin(angle) * RADIUS)
	coin.Parent = folder

	local taken = false
	coin.Touched:Connect(function(hit)
		local player = hit.Parent and Players:GetPlayerFromCharacter(hit.Parent)
		if taken or not player then
			return
		end
		taken = true
		player.leaderstats.Coins.Value += 1
		coin.Transparency = 1
		task.delay(RESPAWN, function()
			coin.Transparency = 0
			taken = false
		end)
	end)
end

print(`UI sample ready: {COUNT} coins`)
