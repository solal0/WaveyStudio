-- Save and load: each player's visit count is kept in a DataStore. Run it
-- twice and the number goes up; in Studio the data stays on this computer.
local DataStoreService = game:GetService("DataStoreService")
local Players = game:GetService("Players")

local store = DataStoreService:GetDataStore("Progress")

local function keyOf(player)
	return "player_" .. player.UserId
end

local function load(player)
	local stats = Instance.new("Folder")
	stats.Name = "leaderstats"
	local visits = Instance.new("IntValue")
	visits.Name = "Visits"
	visits.Parent = stats
	stats.Parent = player

	local ok, saved = pcall(store.GetAsync, store, keyOf(player))
	if not ok then
		warn(`Couldn't load {player.Name}'s progress: {saved}`)
	elseif type(saved) == "table" and type(saved.visits) == "number" then
		visits.Value = saved.visits
	end
	visits.Value += 1
	print(`{player.Name} has visited {visits.Value} time(s)`)
end

local function save(player)
	local stats = player:FindFirstChild("leaderstats")
	if not stats then
		return
	end
	local ok, err = pcall(store.SetAsync, store, keyOf(player), { visits = stats.Visits.Value })
	if not ok then
		warn(`Couldn't save {player.Name}'s progress: {err}`)
	end
end

Players.PlayerAdded:Connect(load)
for _, player in Players:GetPlayers() do
	task.spawn(load, player)
end
Players.PlayerRemoving:Connect(save)
game:BindToClose(function()
	for _, player in Players:GetPlayers() do
		save(player)
	end
end)

print("Save/Load sample ready")
