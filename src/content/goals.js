// The guided path through the MVP. Goals complete in order; `done` reads live game state.
export const GOALS = [
  { text: ['땅에 떨어진 나뭇가지와 돌을 줍는다 (E)', 'Gather branches and loose stones (E)'], done: (g) => g.inv.count('wood') >= 4 && g.inv.count('stone') >= 3 || g.made.axe },
  { text: ['Tab을 열어 돌도끼를 만든다', 'Open Tab and craft a stone axe'], done: (g) => g.made.axe },
  { text: ['나무를 베어 넘긴다. 쓰러지는 쪽을 조심!', 'Fell a tree. Mind where it lands!'], done: (g) => g.stats.trees > 0 },
  { text: ['건축 망치를 만들고 작업대를 놓는다', 'Craft a builder hammer and place a workbench'], done: (g) => g.building.list.some((p) => p.type === 'bench') },
  { text: ['화덕을 놓고 고기를 구워 먹는다', 'Place a hearth, roast some meat and eat it'], done: (g) => g.player.food.some((f) => f.id === 'roast' || f.id === 'stew') || g.stats.bosses > 0 },
  { text: ['지붕 있는 집을 짓고 불가에서 포근해진다', 'Build a roof over a fire and get cozy'], done: (g) => g.cozy || g.stats.bosses > 0 },
  { text: ['부싯돌 곡괭이로 고원의 하늘유리를 캔다', 'Mine highland skyglass with a flint pick'], done: (g) => g.made.skysteel || g.inv.count('skyglass') >= 4 },
  { text: ['가마를 지어 하늘강철을 굽는다', 'Build a kiln and fire skysteel'], done: (g) => g.made.skysteel },
  { text: ['부름의 풍경을 만들어 울림의 고리(지도의 종)로 간다', 'Craft a calling chime and reach the Tolling Ring (bell on the map)'], done: (g) => g.stats.rung > 0 },
  { text: ['늙은 종지기를 쓰러뜨린다', 'Bring down the Old Toller'], done: (g) => g.stats.bosses > 0 },
  { text: ['날개천을 펴고 군도를 누빈다. 다음 이야기는 당신의 PR로!', 'Ride the sail. The next chapter is your PR!'], done: () => false },
];
