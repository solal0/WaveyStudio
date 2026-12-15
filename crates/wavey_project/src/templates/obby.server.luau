-- Obstacle course: lava resets you, a checkpoint is where you come back,
-- and the flag at the end counts a win.
local Players = game:GetService("Players")
local course = workspace:WaitForChild("Course")

local checkpoints = {} -- player -> the last checkpoint touched
local finished = {} -- player -> true while a win is being counted

local function onPlayer(player)
	local stats = Instance.new("Folder")
	stats.Name = "leaderstats"
	local wins = Instance.new("IntValue")
	wins.Name = "Wins"
	wins.Parent = stats
	stats.Parent = player
	player.CharacterAdded:Connect(function(character)
		local checkpoint = checkpoints[player]
		if checkpoint then
			local root = character:WaitForChild("HumanoidRootPart")
			task.wait()
			root.CFrame = checkpoint.CFrame + Vector3.new(0, 4, 0)
		end
	end)
end

Players.PlayerAdded:Connect(onPlayer)
for _, player in Players:GetPlayers() do
	onPlayer(player)
end
Players.PlayerRemoving:Connect(function(player)
	checkpoints[player] = nil
	finished[player] = nil
end)

local function playerOf(hit)
	return hit.Parent and Players:GetPlayerFromCharacter(hit.Parent)
end

local lava = 0
for _, part in course:GetDescendants() do
	if not part:IsA("BasePart") then
		continue
	end
	if part.Name == "Lava" then
		lava += 1
		part.Touched:Connect(function(hit)
			local humanoid = hit.Parent and hit.Parent:FindFirstChildOfClass("Humanoid")
			if humanoid then
				humanoid.Health = 0
			end
		end)
	elseif part.Name == "Checkpoint" then
		part.Touched:Connect(function(hit)
			local player = playerOf(hit)
			if player then
				checkpoints[player] = part
			end
		end)
	elseif part.Name == "Finish" then
		part.Touched:Connect(function(hit)
			local player = playerOf(hit)
			if player and not finished[player] then
				finished[player] = true
				player.leaderstats.Wins.Value += 1
				checkpoints[player] = nil
				task.delay(3, function()
					finished[player] = nil
				end)
			end
		end)
	end
end

print(`Obstacle course ready: {lava} lava parts`)
