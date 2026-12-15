-- Raw data: builds the level from files in the project's data folder,
-- read through the Wavey service. levels.csv lists platforms; heights.bin
-- is 16×16 bytes, one column height each.
local Data = game:GetService("Wavey").Data

local folder = Instance.new("Folder")
folder.Name = "FromData"
folder.Parent = workspace

local function hex(color)
	local r, g, b = color:match("^#(%x%x)(%x%x)(%x%x)$")
	if not r then
		return Color3.fromRGB(200, 200, 200)
	end
	return Color3.fromRGB(tonumber(r, 16), tonumber(g, 16), tonumber(b, 16))
end

local platforms = 0
local csv = Data:ReadStringAsync("data/levels.csv")
for line in csv:gmatch("[^\r\n]+") do
	local name, x, y, z, width, depth, color =
		line:match("^([^,]+),([^,]+),([^,]+),([^,]+),([^,]+),([^,]+),([^,]+)$")
	if name and tonumber(x) then
		local part = Instance.new("Part")
		part.Name = name
		part.Anchored = true
		part.Size = Vector3.new(tonumber(width), 1, tonumber(depth))
		part.Position = Vector3.new(tonumber(x), tonumber(y), tonumber(z))
		part.Color = hex(color)
		part.Parent = folder
		platforms += 1
	end
end

local SIDE = 16
local heights = Data:ReadBytesAsync("data/heights.bin")
for i = 0, buffer.len(heights) - 1 do
	local height = buffer.readu8(heights, i) / 32 + 1
	local column = Instance.new("Part")
	column.Name = "Column"
	column.Anchored = true
	column.Size = Vector3.new(2, height, 2)
	column.Position = Vector3.new(40 + (i % SIDE) * 2, height / 2, -16 + (i // SIDE) * 2)
	column.Color = Color3.fromHSV(0.33 - height / 30, 0.6, 0.8)
	column.Parent = folder
end

print(`Raw data sample: {platforms} platforms from levels.csv, {buffer.len(heights)} columns from heights.bin`)
