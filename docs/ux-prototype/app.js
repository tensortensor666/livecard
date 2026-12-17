'use strict';
const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => Array.from(root.querySelectorAll(s));
const icon = name => `<svg class="icon" aria-hidden="true"><use href="#i-${name}"></use></svg>`;
const esc = value => String(value ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const money = cents => `¥${(cents / 100).toLocaleString('zh-CN', {minimumFractionDigits: cents % 100 ? 2 : 0, maximumFractionDigits: 2})}`;
const dateString = value => { const d = new Date(value); return `${d.getFullYear()}-${String(d.getMonth()+1).padStart(2,'0')}-${String(d.getDate()).padStart(2,'0')}`; };
const dateTime = value => new Date(value).toLocaleString('zh-CN', {month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit',hour12:false});
const daysAgo = (n, h = 10) => { const d = new Date(); d.setDate(d.getDate()-n); d.setHours(h,0,0,0); return d.toISOString(); };
const dateOffset = n => dateString(daysAgo(-n));
const today = () => dateString(new Date());
const duration = ms => {
  if (!Number.isFinite(ms) || ms < 0) return '—';
  const m = Math.floor(ms/60000);
  if (m < 1) return '不到 1 分钟';
  if (m < 60) return `${m} 分钟`;
  const h = Math.floor(m/60), d = Math.floor(h/24);
  if (d) return `${d} 天${h%24 ? ` ${h%24} 小时` : ''}`;
  return `${h} 小时${m%60 ? ` ${m%60} 分钟` : ''}`;
};
const uid = prefix => `${prefix}-${crypto.randomUUID ? crypto.randomUUID() : Date.now() + '-' + Math.random()}`;
const clone = obj => JSON.parse(JSON.stringify(obj));
function seed() {
  const tasks = [
    {id:'t1',title:'交电费',createdAt:daysAgo(5),due:dateOffset(-1),remind:'',completedAt:null},
    {id:'t2',title:'预约年度体检',createdAt:daysAgo(2),due:today(),remind:'',completedAt:null},
    {id:'t3',title:'读完《原子习惯》第三章',createdAt:daysAgo(3),due:'',remind:'',completedAt:null},
    {id:'t4',title:'整理本周的购物清单',createdAt:daysAgo(1),due:dateOffset(2),remind:'',completedAt:null},
    {id:'t5',title:'给家里的绿植浇水',createdAt:daysAgo(1),due:today(),remind:'',completedAt:null},
    ...Array.from({length:8},(_,i)=>({id:`tc${i}`,title:['整理桌面文件','取快递','预约洗牙','买一束花','归还图书','整理相册','补充冰箱食材','给朋友回电话'][i],createdAt:daysAgo(i+3,9),due:dateString(daysAgo(i%6,23)),remind:'',completedAt:daysAgo(i%6,14)}))
  ];
  const goals = [
    {id:'g1',title:'旅行基金',target:800000,due:dateOffset(90),createdAt:daysAgo(35),completedAt:null,attainedAt:null,archived:false},
    {id:'g2',title:'换一台新电脑',target:1200000,due:dateOffset(180),createdAt:daysAgo(50),completedAt:null,attainedAt:null,archived:false},
    {id:'g3',title:'给自己买一副耳机',target:150000,due:today(),createdAt:daysAgo(20),completedAt:null,attainedAt:daysAgo(1),archived:false},
    {id:'g4',title:'一本心仪的摄影集',target:30000,due:dateOffset(-2),createdAt:daysAgo(12),completedAt:daysAgo(1),attainedAt:daysAgo(2),archived:false}
  ];
  const entries = [
    {id:'e1',goalId:'g1',kind:'deposit',amount:250000,at:daysAgo(15),note:'第一笔旅行储蓄'},
    {id:'e2',goalId:'g1',kind:'deposit',amount:150000,at:daysAgo(4),note:'本月结余'},
    {id:'e3',goalId:'g1',kind:'deposit',amount:100000,at:daysAgo(1),note:'周末存入'},
    {id:'e4',goalId:'g1',kind:'withdraw',amount:20000,at:daysAgo(0),note:'临时取出'},
    {id:'e5',goalId:'g2',kind:'deposit',amount:300000,at:daysAgo(20),note:'起步储蓄'},
    {id:'e6',goalId:'g2',kind:'deposit',amount:120000,at:daysAgo(3),note:'工资结余'},
    {id:'e7',goalId:'g3',kind:'deposit',amount:100000,at:daysAgo(10),note:'先存一部分'},
    {id:'e8',goalId:'g3',kind:'deposit',amount:50000,at:daysAgo(1),note:'目标达成'},
    {id:'e9',goalId:'g4',kind:'deposit',amount:30000,at:daysAgo(2),note:'摄影集预算'}
  ];
  return {tasks,goals,entries,prefs:{weather:true,todo:true,savings:true,weatherLock:false,todoLock:false,savingsLock:false,celebration:true,notifications:true,weatherNotify:true,todoNotify:true,quiet:true,quietStart:'22:00',quietEnd:'07:00',autostart:false},lastSaved:'刚刚',lastBackup:null};
}
let state = seed();
let ui = {view:'desktop',page:'tasks',taskFilter:'active',goalFilter:'active',range:'week',rangeStart:dateOffset(-6),rangeEnd:today(),cardTab:'todo',syncState:'signedout',future:false,tray:false,draft:null,dirty:false,positions:{}};
let toastTimer, toastUndo, dialogReturnFocus;
const balance = goalId => state.entries.filter(e=>e.goalId===goalId).reduce((s,e)=>s+(e.kind==='deposit'?e.amount:-e.amount),0);
const activeTasks = () => state.tasks.filter(t=>!t.completedAt);
const activeGoals = () => state.goals.filter(g=>!g.completedAt&&!g.archived);
const goalEntries = goalId => state.entries.filter(e=>e.goalId===goalId).sort((a,b)=>new Date(b.at)-new Date(a.at));
const taskById = id => state.tasks.find(t=>t.id===id);
const goalById = id => state.goals.find(g=>g.id===id);
function dueLabel(task) {
  if (!task.due) return '<small>未设置日期</small>';
  const tag = task.due < today() ? 'overdue' : task.due === today() ? 'today' : '';
  const label = task.due < today() ? `逾期 · ${task.due.slice(5).replace('-','月')}日` : task.due === today() ? '今天' : `${task.due.slice(5).replace('-','月')}日`;
  return `<small class="${tag}">${label}${task.remind?' · 已设提醒':''}</small>`;
}
function empty(title, text, action='', label='') {return `<div class="empty">${icon('check')}<h3>${title}</h3><p>${text}</p>${action?`<button class="link" data-action="${action}">${label} ${icon('arrow')}</button>`:''}</div>`;}
function taskRow(t, manager=false) {
  return `<div class="todo-row ${manager?'manager-row':''}" data-task-id="${esc(t.id)}">
    <button class="check-btn ${t.completedAt?'done':''}" data-action="complete-task" data-id="${esc(t.id)}" aria-label="${t.completedAt?'恢复':'完成'}${esc(t.title)}">${t.completedAt?icon('check'):''}</button>
    <button class="task-text" data-action="task-detail" data-id="${esc(t.id)}" title="${esc(t.title)}"><strong>${esc(t.title)}</strong>${t.completedAt?`<small>${dateTime(t.completedAt)} 完成</small>`:dueLabel(t)}</button>
    ${manager&&t.completedAt?`<span class="row-meta">完成历时<br>${duration(new Date(t.completedAt)-new Date(t.createdAt))}</span>`:''}
    ${!t.completedAt?`<button class="grip" draggable="true" data-drag-id="${esc(t.id)}" aria-label="排序${esc(t.title)}，使用上下方向键调整">${icon('grip')}</button>`:''}
  </div>`;
}
function progress(g) {return `<div class="progress ${balance(g.id)>=g.target?'achieved':''}"><span style="width:${Math.min(100,Math.max(0,balance(g.id)/g.target*100))}%"></span></div>`;}
function goalRemaining(g) {const b=balance(g.id);return b>=g.target?(b>g.target?`超出目标 ${money(b-g.target)}`:'已达标 · 待确认完成'):`还差 ${money(g.target-b)}`;}
function goalRow(g,tile=false) {
  return `<button class="${tile?'goal-tile':'goal-card-row'}" data-action="goal-detail" data-id="${esc(g.id)}" aria-label="${esc(g.title)}详情">
    <div class="goal-top"><span>${esc(g.title)}</span>${g.completedAt?'<span class="badge green">已完成</span>':balance(g.id)>=g.target?'<span class="badge green">已达标</span>':`<small>${Math.floor(balance(g.id)/g.target*100)}%</small>`}</div>
    <div class="goal-money"><strong>${money(balance(g.id))}</strong> / ${money(g.target)}</div>${progress(g)}
    <div class="goal-bottom"><span class="${balance(g.id)>=g.target?'success':''}">${g.completedAt?`完成于 ${dateString(g.completedAt)}`:goalRemaining(g)}</span><span>${tile&&g.due?g.due.slice(5).replace('-','月')+'日目标':icon('arrow')}</span></div>
  </button>`;
}
function desktop() {
  const tasks=activeTasks(),goals=activeGoals(),finishedToday=state.tasks.filter(t=>t.completedAt&&dateString(t.completedAt)===today()).length;
  const position = key => {const p=ui.positions[key];return p?` style="transform:translate(${p.x}px,${p.y}px)"`:'';};
  return `<section class="desktop-shell"><div class="desktop-toolbar"><span>${icon('grid')} 桌面预览 <span class="muted">　·　${new Date().toLocaleDateString('zh-CN',{month:'long',day:'numeric',weekday:'long'})}</span></span><span class="muted">拖动标题移动卡片 · 列表独立滚动</span></div>
    <div class="desktop-stage">
      <article class="widget weather-widget" ${state.prefs.weather?'':'hidden'} aria-label="天气卡片"${position('weather')}><img src="weather.png" alt="现有天气卡片：深圳南山，晴，29度，小时与五天预报。静态示例截图。"><button class="weather-hit" data-action="weather-settings" aria-label="打开天气卡片设置">天气设置 ${icon('arrow')}</button></article>
      <article class="widget" ${state.prefs.todo?'':'hidden'} data-widget="todo" aria-label="Todo 卡片"${position('todo')}><header class="widget-header" data-move-widget="todo"><h2>${icon('todo')} 待办</h2><span class="count-pill">${tasks.length} 项</span></header>
        <div class="widget-summary">今天 ${tasks.filter(t=>t.due===today()).length} 项 <span>·</span> <span class="${tasks.some(t=>t.due&&t.due<today())?'overdue':''}">逾期 ${tasks.filter(t=>t.due&&t.due<today()).length} 项</span></div>
        <div class="widget-body">${tasks.length?tasks.map(t=>taskRow(t)).join(''):empty('清单空了','给接下来留点空间','go-tasks','管理待办')}</div>
        <footer class="widget-footer"><span>今天已完成 ${finishedToday} 项</span><button data-action="go-tasks">管理待办 ${icon('arrow')}</button></footer></article>
      <article class="widget" ${state.prefs.savings?'':'hidden'} data-widget="savings" aria-label="攒钱卡片"${position('savings')}><header class="widget-header" data-move-widget="savings"><h2>${icon('wallet')} 攒钱</h2><span class="count-pill">${goals.length} 个计划</span></header>
        <div class="widget-summary">进行中计划余额<strong>${money(goals.reduce((s,g)=>s+balance(g.id),0))}</strong></div><div class="widget-body">${goals.length?goals.map(g=>goalRow(g)).join(''):empty('为下一个期待攒一点','从一项小计划开始','go-goals','创建计划')}</div>
        <footer class="widget-footer"><span>小小积累，慢慢靠近</span><button data-action="go-goals">管理计划 ${icon('arrow')}</button></footer></article>
      ${!state.prefs.weather&&!state.prefs.todo&&!state.prefs.savings?empty('卡片已隐藏','通过右下角托盘重新显示'):''}
    </div><div class="desktop-bottom"><span>示例桌面 · 实际窗口嵌入桌面层，默认不置顶</span><div class="tray-wrap"><button data-action="tray">${icon('grid')} LiveCard 托盘</button>${ui.tray?`<div class="tray-menu"><button data-action="go-tasks">打开管理中心</button>${[['weather','天气'],['todo','Todo'],['savings','攒钱']].map(([k,n])=>`<button data-action="tray-toggle" data-key="${k}">${state.prefs[k]?'✓':'○'} 显示${n}卡片</button>`).join('')}<hr><button data-action="go-settings">设置中心…</button><button data-action="preview-exit">退出应用（说明）</button></div>`:''}</div></div></section>`;
}
const pages = {tasks:['待办管理','把接下来要做的事，放在看得见的地方。'],goals:['攒钱计划','每一笔积累，都离期待近一点。'],stats:['数据统计','看看这一段时间，你完成了什么。'],cards:['卡片设置','三张独立卡片，各自适应你的桌面。'],notifications:['通知与动画','及时提醒，轻轻庆祝。'],general:['通用设置','让 LiveCard 按你的习惯运行。'],data:['数据与备份','本地保存，自由备份。'],sync:['账号与同步','未来版本的个人多设备同步设计。']};
function heading(action='') {const [title,description]=pages[ui.page];return `<div class="page-heading"><div><h2>${title}</h2><p>${description}</p></div>${action}</div>`;}
function statusFooter(settings=false) {return `<div class="center-status"><span><span class="status-dot"></span>${settings?(ui.dirty?'设置有未保存的修改':'设置已保存'):'示例数据 · 当前页面内更新'}${!settings?' · 本地版无需账号':''}</span>${settings?`<div class="inline-actions" style="margin:0"><button class="subtle" data-action="discard-settings" ${ui.dirty?'':'disabled'}>取消修改</button><button class="primary" data-action="save-settings" ${ui.dirty?'':'disabled'}>保存设置</button></div>`:'<span>原型 · 刷新后重置</span>'}</div>`;}
function tasksPage() {
  const filtered=state.tasks.filter(t=>ui.taskFilter==='all'||(ui.taskFilter==='done'?!!t.completedAt:!t.completedAt));
  const list=ui.taskFilter==='done'?[...filtered].sort((a,b)=>new Date(b.completedAt)-new Date(a.completedAt)):filtered;
  return `${heading(`<button class="primary" data-action="add-task">${icon('plus')} 添加待办</button>`)}<div class="filters">${[['active','未完成'],['done','已完成'],['all','全部']].map(([k,n])=>`<button data-task-filter="${k}" class="${ui.taskFilter===k?'active':''}">${n} ${state.tasks.filter(t=>k==='all'||(k==='done'?!!t.completedAt:!t.completedAt)).length}</button>`).join('')}<small>手动排序</small></div><div class="list-panel">${list.length?list.map(t=>taskRow(t,true)).join(''):empty('这里还没有事项','添加一条待办，开始记录日常。','add-task','添加待办')}</div><p class="help-note">${icon('clock')} 完成历时 = 创建到完成的间隔，包含等待时间，不代表实际工作耗时。<br>在桌面勾选、在这里编辑；所有演示操作会同步更新卡片和统计。</p>${statusFooter()}`;
}
function goalsPage() {
  const list=state.goals.filter(g=>ui.goalFilter==='done'?!!g.completedAt:ui.goalFilter==='archived'?g.archived:!g.completedAt&&!g.archived);
  return `${heading(`<button class="primary" data-action="add-goal">${icon('plus')} 创建计划</button>`)}<div class="filters">${[['active','进行中'],['done','已完成'],['archived','已归档']].map(([k,n])=>`<button data-goal-filter="${k}" class="${ui.goalFilter===k?'active':''}">${n}</button>`).join('')}<small>点击计划查看流水</small></div><div class="goal-grid">${list.map(g=>goalRow(g,true)).join('')}</div>${!list.length?empty('还没有计划','给下一份期待留一个位置。','add-goal','创建计划'):''}<p class="help-note">记录存入与取出，余额由流水计算。达到目标金额后，仍由你确认完成计划。<br>完成计划不会自动记一笔取出，归档会保留余额与历史。</p>${statusFooter()}`;
}
function rangeBounds() {
  const end=new Date();end.setHours(23,59,59,999);
  const start=new Date(end);start.setHours(0,0,0,0);
  if(ui.range==='week')start.setDate(start.getDate()-((start.getDay()+6)%7));
  if(ui.range==='month')start.setDate(1);
  if(ui.range==='custom')return [new Date(ui.rangeStart+'T00:00:00'),new Date(ui.rangeEnd+'T23:59:59.999')];
  return [start,end];
}
function rangeLabel(start,end) {return `${dateString(start)} — ${dateString(end)}`;}
function inRange(v,start,end) {return v&&new Date(v)>=start&&new Date(v)<=end;}
function statsFor(start,end) {
  const tasks=state.tasks.filter(t=>inRange(t.completedAt,start,end));
  const finished=state.goals.filter(g=>inRange(g.completedAt,start,end));
  const entries=state.entries.filter(e=>inRange(e.at,start,end));
  const deposit=entries.filter(e=>e.kind==='deposit').reduce((s,e)=>s+e.amount,0),withdraw=entries.filter(e=>e.kind==='withdraw').reduce((s,e)=>s+e.amount,0);
  const withDate=tasks.filter(t=>t.due),onTime=withDate.filter(t=>new Date(t.completedAt)<=new Date(t.due+'T23:59:59.999')).length;
  const avg=tasks.length?tasks.reduce((s,t)=>s+(new Date(t.completedAt)-new Date(t.createdAt)),0)/tasks.length:NaN;
  return {tasks,finished,entries,deposit,withdraw,net:deposit-withdraw,avg,onTime,withDate,attained:state.goals.filter(g=>inRange(g.attainedAt,start,end)).length};
}
function bucketData(start,end) {
  const count=Math.round((new Date(dateString(end)+'T00:00:00')-start)/86400000)+1;
  const size=Math.max(1,Math.ceil(count/31));const buckets=[];
  for(let i=0;i<count;i+=size){const a=new Date(start);a.setDate(a.getDate()+i);const b=new Date(a);b.setDate(b.getDate()+size-1);b.setHours(23,59,59,999);if(b>end)b.setTime(end.getTime());const stats=statsFor(a,b);buckets.push({label:`${a.getMonth()+1}/${a.getDate()}`,full:rangeLabel(a,b),count:stats.tasks.length,deposit:stats.deposit,withdraw:stats.withdraw});}
  return buckets;
}
function barChart(buckets,financial=false) {
  const max=Math.max(1,...buckets.flatMap(b=>financial?[b.deposit,b.withdraw]:[b.count]));
  return `<div class="chart" role="img" aria-label="${financial?'存入与取出趋势':'完成待办趋势'}">${buckets.map((b,i)=>`<div class="bar-group" tabindex="0" title="${b.full}：${financial?'存入 '+money(b.deposit)+'，取出 '+money(b.withdraw):'完成 '+b.count+' 项'}">${financial?`<div class="bar" style="height:${b.deposit/max*100}%"></div><div class="bar withdraw" style="height:${b.withdraw/max*100}%"></div>`:`<div class="bar" style="height:${b.count/max*100}%"></div>`}${buckets.length<=10||i%Math.ceil(buckets.length/7)===0?`<span class="bar-label">${b.label}</span>`:''}</div>`).join('')}</div>`;
}
function statsPage() {
  const [start,end]=rangeBounds();const s=statsFor(start,end);const prevEnd=new Date(start-1);const prevStart=new Date(prevEnd-(end-start));const p=statsFor(prevStart,prevEnd);const buckets=bucketData(start,end);
  const change=(now,before,unit='项')=>`较上一等长期间 ${now-before>0?'+':''}${now-before} ${unit}`;
  return `${heading(`<div class="range-pills">${[['today','今天'],['week','本周'],['month','本月'],['custom','自定义']].map(([k,n])=>`<button data-range="${k}" class="${ui.range===k?'active':''}">${n}</button>`).join('')}</div>`)}${ui.range==='custom'?`<div class="custom-range"><input type="date" data-custom="start" value="${ui.rangeStart}" aria-label="统计开始日期"><span>至</span><input type="date" data-custom="end" value="${ui.rangeEnd}" aria-label="统计结束日期"></div>`:''}<div class="help-note" style="margin-top:-10px">${rangeLabel(start,end)} · 按完成日期和流水发生日期统计</div>
    <div class="metric-grid"><div class="metric"><small>完成 Todo</small><strong>${s.tasks.length}<span style="font-size:12px"> 项</span></strong><span class="delta">${change(s.tasks.length,p.tasks.length)}</span></div><div class="metric"><small>平均完成历时</small><strong class="compact">${duration(s.avg)}</strong><span class="delta">创建 → 完成，含等待</span></div><div class="metric"><small>完成攒钱计划</small><strong>${s.finished.length}<span style="font-size:12px"> 个</span></strong><span class="delta">${change(s.finished.length,p.finished.length,'个')}</span></div><div class="metric"><small>期间净存入</small><strong class="compact">${money(s.net)}</strong><span class="delta">存入 − 取出</span></div></div>
    <div class="chart-grid"><section class="panel"><div class="chart-head"><h3>Todo 完成趋势</h3><small>${buckets.length>14?'聚合显示':'每日完成'}</small></div>${barChart(buckets)}<div class="chart-caption">${s.tasks.length?`期间共完成 ${s.tasks.length} 项，继续按自己的节奏来。`:'这个期间还没有完成记录。'}</div></section><section class="panel"><div class="chart-head"><h3>攒钱金额趋势</h3><small>人民币 · 元</small></div>${barChart(buckets,true)}<div class="chart-caption"><span>存入 ${money(s.deposit)} · 取出 ${money(s.withdraw)}</span></div><div class="legend"><span><i></i>存入</span><span><i class="warm"></i>取出</span></div></section></div>
    <section class="panel"><div class="chart-head"><h3>当前状态</h3><small>不受上方时间范围影响</small></div><div class="current-grid"><div><small>未完成 Todo</small><strong>${activeTasks().length} 项</strong></div><div><small>逾期 Todo</small><strong>${activeTasks().filter(t=>t.due&&t.due<today()).length} 项</strong></div><div><small>进行中计划</small><strong>${activeGoals().length} 个</strong></div><div><small>全部计划总余额</small><strong>${money(state.goals.reduce((sum,g)=>sum+balance(g.id),0))}</strong></div></div></section>
    <details class="panel"><summary style="font-size:11px;cursor:pointer;color:var(--accent)">更多指标与统计口径</summary><div class="stat-detail"><p>按时完成率<strong>${s.withDate.length?Math.round(s.onTime/s.withDate.length*100)+'%':'—'}</strong>仅统计有截止日期的已完成事项</p><p>期间达标计划<strong>${s.attained} 个</strong>金额达标与手动完成分开</p><p>平均计划完成历时<strong>${duration(s.finished.length?s.finished.reduce((sum,g)=>sum+(new Date(g.completedAt)-new Date(g.createdAt)),0)/s.finished.length:NaN)}</strong>创建到手动完成</p></div><p>完成历时不代表实际工作耗时。撤销完成会回退统计；归档保留历史；总余额包含已完成和已归档计划的余额。金额由整数分流水计算，取出会减少净存入。没有记录的平均值显示“—”。</p></details>${statusFooter()}`;
}
function switchRow(title,description,key,prefs) {return `<div class="setting-row"><div><strong>${title}</strong><small>${description}</small></div><button role="switch" aria-checked="${prefs[key]}" aria-label="${title}" class="switch" data-pref="${key}"></button></div>`;}
function draftPrefs() {return ui.draft||state.prefs;}
function cardsPage() {
  const prefs=draftPrefs(),tab=ui.cardTab,names={weather:'天气',todo:'Todo',savings:'攒钱'};
  return `${heading()}<div class="filters">${Object.entries(names).map(([k,n])=>`<button data-card-tab="${k}" class="${tab===k?'active':''}">${n}卡片</button>`).join('')}</div><section class="panel"><h3>${names[tab]}卡片</h3>${switchRow('显示卡片','仅影响这张卡片，其余卡片继续显示',tab,prefs)}${switchRow('锁定位置','锁定后无法拖动标题移动卡片',`${tab}Lock`,prefs)}<div class="setting-row"><div><strong>卡片位置</strong><small>超出显示器范围时自动恢复到可见位置</small></div><button class="secondary" data-action="reset-position" data-key="${tab}">重置位置</button></div></section>
    ${tab==='weather'?`<section class="panel"><h3>天气服务与位置</h3><div class="form-grid" style="margin-top:13px"><div class="field"><label for="weather-source">天气来源</label><select id="weather-source" data-setting-input><option>彩云天气</option><option>和风天气</option></select></div><div class="field"><label for="weather-place">地点</label><input id="weather-place" value="深圳 · 南山" data-setting-input></div></div><p>沿用现有来源、经纬度、网络定位及更新频率设置。此原型不请求天气接口，保存仅演示反馈。</p></section>`:`<section class="panel"><h3>外观与内容</h3><div class="setting-row"><div><strong>固定青灰渐变</strong><small>与管理中心共享字体、留白和浅蓝强调</small></div><span class="badge">统一风格</span></div><div class="setting-row"><div><strong>${tab==='todo'?'全部未完成事项':'全部未完成计划'}</strong><small>${tab==='todo'?'手动排序，日期不改变顺序':'按创建顺序展示，点击进入计划详情'}</small></div><span class="badge">列表独立滚动</span></div><div class="setting-row"><div><strong>默认尺寸</strong><small>与天气卡片对齐，首版固定尺寸</small></div><span style="font-size:12px;color:var(--muted)">360 × 405</span></div></section>`}${statusFooter(true)}`;
}
function notificationsPage() {
  const prefs=draftPrefs();return `${heading()}<section class="panel"><h3>系统通知</h3>${switchRow('允许系统通知','Windows 通知权限仍需在系统中开启','notifications',prefs)}${switchRow('天气提醒','雨雪与恶劣天气沿用现有通知规则','weatherNotify',prefs)}${switchRow('待办提醒','提醒时间在每条待办的详情中设置','todoNotify',prefs)}</section><section class="panel"><h3>免打扰</h3>${switchRow('启用免打扰','天气与 Todo 共用，免打扰内不弹出自动通知','quiet',prefs)}<div class="setting-row"><div><strong>时间范围</strong><small>允许跨午夜；开始与结束相同表示全天可提醒</small></div><div class="quiet-times"><input type="time" value="${prefs.quietStart}" data-pref-input="quietStart" aria-label="免打扰开始"><span>—</span><input type="time" value="${prefs.quietEnd}" data-pref-input="quietEnd" aria-label="免打扰结束"></div></div></section><section class="panel"><h3>完成时，庆祝一下</h3>${switchRow('完成时庆祝动画','Todo 少量彩纸，手动完成攒钱计划时更明显；默认无声','celebration',prefs)}<div class="setting-row"><div><strong>遵循减少动态效果</strong><small>系统开启后，使用静态完成反馈</small></div><button class="secondary" data-action="preview-celebration">预览庆祝</button></div></section><p class="help-note">原型不发送系统通知。首版实际提醒依赖 LiveCard 运行；动画不抢焦点、不阻塞后续操作。</p>${statusFooter(true)}`;
}
function generalPage() {const prefs=draftPrefs();return `${heading()}<section class="panel"><h3>启动与运行</h3>${switchRow('开机启动','登录 Windows 后启动 LiveCard，已有偏好会保留','autostart',prefs)}<div class="setting-row"><div><strong>关闭管理中心后继续运行</strong><small>三张桌面卡片和提醒继续工作，退出通过托盘执行</small></div><span class="badge">默认行为</span></div></section><section class="panel"><h3>启动时显示的卡片</h3>${switchRow('天气卡片','记住这张卡片的显隐与位置','weather',prefs)}${switchRow('Todo 卡片','待办数据保存在本地','todo',prefs)}${switchRow('攒钱卡片','计划与流水保存在本地','savings',prefs)}</section><p class="help-note">窗口位置、显隐、锁定和开机启动属于设备设置，未来不会同步到其他设备。</p>${statusFooter(true)}`;}
function dataPage() {return `${heading()}<div class="sync-banner">${icon('data')}<div><h3>正在使用本地模式</h3><p>无需账号，离线也能管理待办和攒钱。</p></div><span class="badge green" style="margin-left:auto">本地版</span></div><section class="panel"><h3>备份与恢复</h3><div class="setting-row"><div><strong>导出备份</strong><small>${state.tasks.length} 条待办 · ${state.goals.length} 个计划 · ${state.entries.length} 笔流水</small></div><button class="secondary" data-action="export">${icon('download')} 导出演示数据</button></div><div class="setting-row"><div><strong>恢复前预览</strong><small>默认按 ID 合并，替换全部数据前需要确认</small></div><button class="secondary" data-action="restore-preview">演示恢复流程</button></div><div class="setting-row"><div><strong>最近备份</strong><small>${state.lastBackup?dateTime(state.lastBackup):'尚未导出'}</small></div></div></section><section class="panel"><h3>未来：个人多设备同步</h3><p>同步 Todo、攒钱计划和流水；保留本地使用能力，位置与显隐按设备保存。第一版尚未接入云端。</p><div class="inline-actions"><button class="secondary" data-action="future-sync">查看未来同步设计 ${icon('arrow')}</button></div></section><p class="help-note">此原型只导出示例 JSON，不读取或修改你的个人数据。实际本地持久化与系统文件选择器在 Rust 实现阶段完成。</p>${statusFooter()}`;}
function syncPage() {
  const names={signedout:'未登录',merge:'首次合并',syncing:'同步中',synced:'已同步',offline:'离线',expired:'登录过期',conflict:'冲突',signout:'登出'};
  const content={
    signedout:`<div class="sync-banner">${icon('cloud')}<div><h3>让日常，跟着你走</h3><p>个人账号同步待办、攒钱计划与流水，本地数据仍然可用。</p></div></div><section class="panel"><h3>邮箱验证码登录</h3><div class="field" style="margin-top:13px"><label for="demo-email">邮箱地址（仅示意，不会发送邮件）</label><input type="email" id="demo-email" placeholder="you@example.com"></div><button class="primary" data-sync-state="merge">预览登录后的合并</button></section>`,
    merge:`<div class="sync-banner">${icon('cloud')}<div><h3>保留本机内容，合并到账号</h3><p>首次登录不会静默覆盖你的本地记录。</p></div></div><div class="comparison"><section class="panel"><h4>这台电脑</h4><strong>${state.tasks.length} 条待办 · ${state.goals.length} 个计划</strong><p>${state.entries.length} 笔流水，本机原始内容保留</p></section><section class="panel"><h4>云端示例</h4><strong>6 条待办 · 2 个计划</strong><p>同 ID 记录不重复，冲突另行确认</p></section></div><p class="help-note">此为未来流程演示；实际合并前会检查版本，按独立 ID 去重。</p><button class="primary" data-sync-state="syncing">预览确认合并</button>`,
    syncing:`<div class="sync-banner">${icon('cloud')}<div><h3>正在同步…</h3><p>待上传 3 条 · 待下载 2 条，本地操作可以继续。</p></div></div><p class="help-note">网络中断时保留待同步记录，不撤销已保存的本地修改。</p><button class="secondary" data-sync-state="synced">预览同步完成</button>`,
    synced:`<div class="sync-banner">${icon('check')}<div><h3>已同步</h3><p>最近同步：刚刚 · 个人账号 · 这台 Windows 电脑</p></div><span class="badge green" style="margin-left:auto">未来状态示例</span></div><section class="panel"><h3>同步范围</h3><p>Todo 与完成历史 · 攒钱目标与每笔流水。桌面位置、显隐与通知设备偏好保留在本机。</p></section><button class="secondary" data-sync-state="signout">预览退出登录</button>`,
    offline:`<div class="sync-banner">${icon('cloud')}<div><h3>离线，修改已保存在本机</h3><p>3 条记录等待同步，联网后自动继续。</p></div></div><section class="panel"><h3>你可以继续使用</h3><p>创建待办、记录存入与取出、查看统计。状态仅表示云端暂未更新，不代表本地保存失败。</p></section><button class="secondary" data-sync-state="syncing">预览恢复网络</button>`,
    expired:`<div class="sync-banner">${icon('cloud')}<div><h3>需要重新登录</h3><p>本地数据仍然可用，待同步修改不会丢弃。</p></div></div><button class="primary" data-sync-state="signedout">预览重新登录</button>`,
    conflict:`<div class="sync-banner">${icon('todo')}<div><h3>这条待办有两处修改</h3><p>请选择要保留的版本。其余记录可继续同步。</p></div></div><div class="comparison"><section class="panel"><h4>本机 · 刚刚修改</h4><strong>预约年度体检</strong><p>日期：今天</p></section><section class="panel"><h4>另一台设备 · 2 分钟前</h4><strong>周三预约体检</strong><p>日期：${dateOffset(3)}</p></section></div><div class="inline-actions"><button class="primary" data-action="resolve-conflict" data-choice="本机版本">保留本机</button><button class="secondary" data-action="resolve-conflict" data-choice="云端版本">保留云端</button><button class="secondary" data-action="resolve-conflict" data-choice="两份任务">保留两份任务</button></div><p class="help-note">此例为任务标题冲突。同一笔金额流水冲突仅选择一个有效版本，不提供复制成两笔的快捷操作。</p>`,
    signout:`<div class="sync-banner">${icon('cloud')}<div><h3>退出登录后，本机副本怎么办？</h3><p>有待上传内容时，先完成同步或导出备份。</p></div></div><div class="inline-actions"><button class="primary" data-action="demo-signout" data-choice="保留本机副本">保留本机副本</button><button class="secondary" data-action="demo-signout" data-choice="移除本机账号副本">移除本机账号副本</button></div><p class="help-note">此处仅展示交互反馈，不会删除原型或真实数据。</p>`
  };
  return `${heading()}<div class="future-label">后续版本设计预览 · 所有云端状态均为模拟，不发送登录邮件或网络请求</div><div class="sync-state-buttons">${Object.entries(names).map(([k,n])=>`<button data-sync-state="${k}" class="${ui.syncState===k?'active':''}">${n}</button>`).join('')}</div>${content[ui.syncState]}<div class="help-note">云端初选 Supabase 托管后端，通过 HTTPS 接入 Rust。实施前验证国内可达性、账号邮件与成本，首版本地使用不受选型影响。</div>${statusFooter()}`;
}
function center() {
  const nav=(key,name,ic)=>`<button class="side-nav ${ui.page===key?'active':''}" data-page="${key}" title="${name}" aria-label="${name}">${icon(ic)}<span>${name}</span></button>`;
  const renderers={tasks:tasksPage,goals:goalsPage,stats:statsPage,cards:cardsPage,notifications:notificationsPage,general:generalPage,data:dataPage,sync:syncPage};
  return `<section class="center-shell"><div class="native-bar"><span>LiveCard · 管理中心</span><span aria-hidden="true">— □ ×</span></div><div class="center-layout"><aside class="sidebar"><div class="sidebar-brand">LiveCard<small>让日常，融入桌面</small></div><div class="nav-label">日常管理</div>${nav('tasks','待办管理','todo')}${nav('goals','攒钱计划','wallet')}${nav('stats','数据统计','chart')}<div class="nav-label">偏好设置</div>${nav('cards','卡片设置','grid')}${nav('notifications','通知与动画','bell')}${nav('general','通用设置','gear')}<div class="nav-label">数据</div>${nav('data','数据与备份','data')}${ui.future?nav('sync','同步预览','cloud'):''}<div class="sidebar-status"><span class="status-dot"></span>本地模式<small>第一版无需登录</small></div></aside><div class="center-main">${renderers[ui.page]()}</div></div></section>`;
}
function notes() {return `<div class="notes-grid"><section class="notes-panel"><span class="eyebrow">01 / 产品结构</span><h2>三张卡片，一个中心</h2><p>天气继续使用动态场景，Todo 与攒钱采用固定青灰渐变。分别移动、独立显隐、共用托盘和管理中心。</p><div class="swatches"><span style="background:#1f3545"></span><span style="background:#3c5564"></span><span style="background:#97d3eb"></span><span style="background:#99dbbe"></span><span style="background:#fbac97"></span></div><table class="spec-table"><tr><td>卡片</td><td>360 × 405 · 圆角 18 · 内边距 18</td></tr><tr><td>正文</td><td>14–15 px · 辅助文字 11–12 px</td></tr><tr><td>配色</td><td>青灰渐变 / 浅蓝强调 / 暖色逾期</td></tr><tr><td>窗口</td><td>桌面层 · 不置顶 · 记住位置</td></tr></table></section><section class="notes-panel"><span class="eyebrow">02 / 待办与完成</span><h2>记录下一步，轻轻庆祝</h2><div class="flow"><span>添加待办</span>${icon('arrow')}<span>桌面勾选</span>${icon('arrow')}<span>庆祝 / 撤销</span></div><p>日期与提醒可选；手动排序；编辑在管理中心。动画无声，不阻塞连续完成，支持关闭和减少动态效果。</p><h3>完成历时</h3><p>原始创建时间 → 有效完成时间。包含等待，不代表实际工作耗时。无需开始 / 暂停。撤销后统计回退，再次完成按新时间计入。</p></section><section class="notes-panel"><span class="eyebrow">03 / 攒钱与统计</span><h2>每笔积累，有迹可循</h2><div class="flow"><span>创建目标</span>${icon('arrow')}<span>记录流水</span>${icon('arrow')}<span>达标</span>${icon('arrow')}<span>手动完成</span></div><p>金额以整数分保存，存入和取出构成余额；完成计划不自动产生支出。纠错重算，归档保留历史。</p><h3>统计</h3><p>完成数、平均完成历时、计划完成数、净存入、趋势。默认本周，可切今天 / 本月 / 自定义。当前总余额与进行中数量明确为时点数据。</p></section><section class="notes-panel"><span class="eyebrow">04 / 本地与云端</span><h2>先本地可用，再个人同步</h2><p>首版无需账号，本地保存、备份与恢复。后续同步任务、目标、流水和完成历史；设备位置不同步。</p><h3>未来 UX</h3><p>登录 → 合并预览 → 自动同步。离线保留修改，版本冲突可处理。云端初选 Supabase，实际国内网络和服务费用待接入阶段验证。</p><h3>技术</h3><p>原生应用继续使用 Rust + wgpu + egui，复用桌面窗口、主题、托盘与通知。本 HTML 仅为可操作的 UX 设计原型。</p><button class="secondary" data-action="future-sync" style="margin-top:12px">查看未来同步状态 ${icon('arrow')}</button></section></div>`;}
function render() {
  $('#workspace').innerHTML=ui.view==='desktop'?desktop():ui.view==='center'?center():notes();
  $$('[data-view]').forEach(b=>b.classList.toggle('active',b.dataset.view===ui.view));
}
function navigate(page,view='center') {ui.view=view;ui.page=page;ui.tray=false;render();}
function markSaved() {state.lastSaved=new Date().toISOString();render();}
function toast(text,undo=null) {
  clearTimeout(toastTimer);toastUndo=undo;
  $('#toast-root').innerHTML=`<div class="toast"><span>${esc(text)}</span>${undo?'<button data-action="undo">撤销</button>':'<button data-action="dismiss-toast" aria-label="关闭提示">×</button>'}</div>`;
  toastTimer=setTimeout(()=>{$('#toast-root').innerHTML='';toastUndo=null;},undo?20000:4200);
}
function celebrate(rect,large=false,force=false) {
  const prefs=force?draftPrefs():state.prefs;
  if(!prefs.celebration||matchMedia('(prefers-reduced-motion: reduce)').matches)return;
  const x=rect?rect.left+rect.width/2:innerWidth/2,y=rect?rect.top+rect.height/2:innerHeight/2;
  const colors=['#97d3eb','#99dbbe','#f9d896','#fbac97','#ded2f6'];
  for(let i=0;i<(large?48:18);i++){const p=document.createElement('i');p.className=`confetti ${large?'large':''}`;p.style.left=x+'px';p.style.top=y+'px';p.style.background=colors[i%colors.length];p.style.setProperty('--dx',(Math.random()-.5)*(large?480:180)+'px');p.style.setProperty('--dy',(Math.random()-.55)*(large?370:160)+90+'px');p.style.setProperty('--rotation',Math.random()*720+'deg');$('#confetti-root').appendChild(p);setTimeout(()=>p.remove(),large?1350:900);}
}
function modal(title,content,wide=false) {
  dialogReturnFocus=document.activeElement;
  $('#modal-root').innerHTML=`<div class="modal-backdrop"><section class="modal ${wide?'wide':''}" role="dialog" aria-modal="true" aria-labelledby="modal-title"><header class="modal-top"><h2 id="modal-title">${esc(title)}</h2><button class="close-btn" data-action="close-modal" aria-label="关闭对话框">${icon('close')}</button></header>${content}</section></div>`;
  setTimeout(()=>{const input=$('input:not([type="hidden"]),select,textarea', $('.modal'));(input||$('.close-btn')).focus();},30);
}
function closeModal() {$('#modal-root').innerHTML='';if(dialogReturnFocus?.isConnected)dialogReturnFocus.focus();}
function taskForm(id='') {
  const t=id?taskById(id):null;
  modal(t?'编辑待办':'添加待办',`<form id="task-form" data-id="${id}"><div class="field"><label for="task-title">事项名称 *</label><input id="task-title" name="title" maxlength="120" required value="${esc(t?.title||'')}" placeholder="例如：预约年度体检"></div><div class="field"><label for="task-due">截止日期（可选）</label><input id="task-due" name="due" type="date" value="${t?.due||''}"><small>没有日期的事项保留在清单，不计为逾期。</small></div><div class="field"><label for="task-remind">提醒时间（可选）</label><input id="task-remind" name="remind" type="datetime-local" value="${t?.remind||''}"><small>由运行中的 Windows 应用提醒，遵循免打扰设置。</small></div><p class="form-error" role="alert"></p><div class="modal-actions"><button type="button" class="secondary" data-action="close-modal">取消</button><button class="primary" type="submit">${t?'保存修改':'添加待办'}</button></div></form>`);
}
function taskDetail(id) {
  const t=taskById(id);navigate('tasks');
  modal('待办详情',`<h3 style="font-size:19px;font-weight:400;margin:0 0 18px">${esc(t.title)}</h3><section class="panel"><div class="setting-row"><div><strong>创建时间</strong></div><span style="font-size:12px">${dateTime(t.createdAt)}</span></div><div class="setting-row"><div><strong>截止日期</strong></div><span style="font-size:12px">${t.due||'未设置'}</span></div><div class="setting-row"><div><strong>提醒</strong></div><span style="font-size:12px">${t.remind?dateTime(t.remind):'未设置'}</span></div>${t.completedAt?`<div class="setting-row"><div><strong>完成时间</strong></div><span style="font-size:12px">${dateTime(t.completedAt)}</span></div><div class="setting-row"><div><strong>完成历时</strong><small>包含等待时间</small></div><span style="font-size:12px">${duration(new Date(t.completedAt)-new Date(t.createdAt))}</span></div>`:''}</section><div class="inline-actions"><button class="primary" data-action="complete-task" data-id="${id}">${t.completedAt?'恢复未完成':'完成事项'}</button><button class="secondary" data-action="edit-task" data-id="${id}">编辑</button><button class="danger" data-action="delete-task" data-id="${id}">删除</button></div>`);
}
function goalForm(id='') {
  const g=id?goalById(id):null;
  modal(g?'编辑计划':'创建攒钱计划',`<form id="goal-form" data-id="${id}"><div class="field"><label for="goal-title">计划名称 *</label><input id="goal-title" name="title" maxlength="80" required value="${esc(g?.title||'')}" placeholder="例如：旅行基金"></div><div class="field"><label for="goal-target">目标金额（人民币）*</label><input id="goal-target" name="target" type="number" min="0.01" max="100000000" step="0.01" required value="${g?g.target/100:''}" placeholder="8000.00"><small>已有存款请创建后记录第一笔存入，保留来源。</small></div><div class="field"><label for="goal-due">目标日期（可选）</label><input id="goal-due" name="due" type="date" value="${g?.due||''}"></div><p class="form-error" role="alert"></p><div class="modal-actions"><button type="button" class="secondary" data-action="close-modal">取消</button><button class="primary" type="submit">${g?'保存修改':'创建计划'}</button></div></form>`);
}
function goalDetail(id) {
  const g=goalById(id),entries=goalEntries(id),b=balance(id);navigate('goals');
  modal(g.title,`<div class="detail-title-line"><span class="muted" style="font-size:11px">当前余额</span><span class="badge ${g.completedAt?'green':''}">${g.completedAt?'已完成':g.archived?'已归档':b>=g.target?'已达标 · 待确认完成':'进行中'}</span></div><div class="detail-metric">${money(b)} <small>/ ${money(g.target)}</small></div>${progress(g)}<p class="help-note">${g.completedAt?`完成于 ${dateTime(g.completedAt)} · 计划历时 ${duration(new Date(g.completedAt)-new Date(g.createdAt))}`:goalRemaining(g)}${g.due?' · 目标日期 '+g.due:''}</p><div class="inline-actions"><button class="primary" data-action="add-entry" data-id="${id}">${icon('plus')} 记一笔</button><button class="secondary" data-action="complete-goal" data-id="${id}">${g.completedAt?'恢复进行中':'完成计划'}</button><button class="secondary" data-action="edit-goal" data-id="${id}">编辑计划</button><button class="secondary" data-action="archive-goal" data-id="${id}">${g.archived?'取消归档':'归档'}</button></div><h3 style="font-size:14px;font-weight:400;margin:24px 0 8px">流水记录 <span style="color:var(--muted);font-size:11px">${entries.length} 笔</span></h3><section class="panel" style="padding:0 16px">${entries.length?entries.map(e=>`<div class="transaction-row"><div><span>${esc(e.note||(e.kind==='deposit'?'存入':'取出'))}</span><small>${dateString(e.at)} · ${e.kind==='deposit'?'存入':'取出'}</small></div><div style="text-align:right"><span class="transaction-amount ${e.kind==='deposit'?'success':'overdue'}">${e.kind==='deposit'?'+':'−'}${money(e.amount)}</span><div class="entry-actions"><button data-action="edit-entry" data-id="${e.id}">修改</button><button data-action="delete-entry" data-id="${e.id}">删除</button></div></div></div>`).join(''):empty('还没有流水','记下第一笔存入。')}</section><p class="help-note">余额由存入减取出计算。这里只记录金额，不执行转账。修改流水会重新计算统计。</p>`,true);
}
function entryForm(goalId,entryId='') {
  const e=entryId?state.entries.find(e=>e.id===entryId):null,g=goalById(goalId);
  modal(e?'修改流水':'记一笔',`<form id="entry-form" data-goal-id="${goalId}" data-id="${entryId}"><p class="help-note" style="margin-top:-8px">${esc(g.title)} · 当前余额 ${money(balance(goalId))}</p><div class="form-grid"><div class="field"><label for="entry-kind">类型</label><select name="kind" id="entry-kind"><option value="deposit">存入</option><option value="withdraw" ${e?.kind==='withdraw'?'selected':''}>取出</option></select></div><div class="field"><label for="entry-amount">金额（人民币）*</label><input name="amount" id="entry-amount" type="number" min="0.01" max="100000000" step="0.01" required value="${e?e.amount/100:''}" placeholder="500.00"></div></div><div class="field"><label for="entry-date">发生日期</label><input name="at" id="entry-date" type="date" required value="${e?dateString(e.at):today()}" max="${today()}"></div><div class="field"><label for="entry-note">备注（可选）</label><input name="note" id="entry-note" maxlength="120" value="${esc(e?.note||'')}" placeholder="例如：本月结余"></div><p class="form-error" role="alert"></p><div class="modal-actions"><button type="button" class="secondary" data-action="goal-detail" data-id="${goalId}">返回详情</button><button class="primary" type="submit">保存流水</button></div></form>`);
}
function refreshAttainment(goalId) {const g=goalById(goalId);if(balance(goalId)>=g.target){if(!g.attainedAt)g.attainedAt=new Date().toISOString();}else g.attainedAt=null;}
function finishGoal(id,rect) {
  const g=goalById(id),old=clone(g);g.completedAt=new Date().toISOString();closeModal();markSaved();celebrate(rect,true);toast(`「${g.title}」已完成，值得庆祝！`,()=>{Object.assign(goalById(id),old);markSaved();});
}
function restorePreview() {const restored=seed();modal('恢复备份前，先确认',`<p class="help-note">演示备份：初始示例数据。按 ID 合并，不重复累计任务或流水。</p><div class="restore-summary"><div class="metric"><small>待办</small><strong>${restored.tasks.length}</strong></div><div class="metric"><small>计划</small><strong>${restored.goals.length}</strong></div><div class="metric"><small>流水</small><strong>${restored.entries.length}</strong></div></div><section class="panel"><h3>默认：保留现有，合并缺失记录</h3><p>已存在的 ID 保留当前版本；缺失记录才加入。真实版本会检查修改时间与冲突。替换全部数据需要二次确认。</p></section><div class="modal-actions"><button class="secondary" data-action="close-modal">取消</button><button class="secondary" data-action="restore-replace-confirm">替换全部…</button><button class="primary" data-action="restore-merge">合并示例备份</button></div>`);}
function exportData() {const data={format:'livecard-ux-demo-v1',exportedAt:new Date().toISOString(),tasks:state.tasks,goals:state.goals,entries:state.entries};const url=URL.createObjectURL(new Blob([JSON.stringify(data,null,2)],{type:'application/json'}));const a=document.createElement('a');a.href=url;a.download=`LiveCard-示例备份-${today()}.json`;a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);state.lastBackup=new Date().toISOString();render();toast('已导出演示备份，不包含真实个人数据');}
document.addEventListener('click',event=>{
  const b=event.target.closest('button');if(!b)return;
  const rect=b.getBoundingClientRect(),{action,id,key}=b.dataset;
  if(b.dataset.view){ui.view=b.dataset.view;render();return;}
  if(b.dataset.page){navigate(b.dataset.page);return;}
  if(b.dataset.taskFilter){ui.taskFilter=b.dataset.taskFilter;render();return;}
  if(b.dataset.goalFilter){ui.goalFilter=b.dataset.goalFilter;render();return;}
  if(b.dataset.range){ui.range=b.dataset.range;render();return;}
  if(b.dataset.cardTab){ui.cardTab=b.dataset.cardTab;render();return;}
  if(b.dataset.syncState){ui.syncState=b.dataset.syncState;render();return;}
  if(b.dataset.pref){ui.draft=ui.draft||clone(state.prefs);ui.draft[b.dataset.pref]=!ui.draft[b.dataset.pref];ui.dirty=true;render();return;}
  switch(action){
    case 'reset':closeModal();state=seed();ui.draft=null;ui.dirty=false;ui.positions={};ui.taskFilter='active';ui.goalFilter='active';render();toast('示例数据已重置');break;
    case 'tray':ui.tray=!ui.tray;render();break;
    case 'tray-toggle':state.prefs[key]=!state.prefs[key];if(ui.draft)ui.draft[key]=state.prefs[key];render();break;
    case 'preview-exit':toast('实际应用会退出全部卡片与后台提醒；此处仅为说明');break;
    case 'go-tasks':navigate('tasks');break;
    case 'go-goals':navigate('goals');break;
    case 'go-settings':navigate('general');break;
    case 'weather-settings':ui.cardTab='weather';navigate('cards');break;
    case 'add-task':taskForm();break;
    case 'edit-task':taskForm(id);break;
    case 'task-detail':taskDetail(id);break;
    case 'complete-task':{
      const t=taskById(id),old=t.completedAt;t.completedAt=old?null:new Date().toISOString();closeModal();markSaved();if(!old)celebrate(rect);toast(old?'已恢复未完成':`已完成「${t.title}」`,()=>{taskById(id).completedAt=old;markSaved();});break;
    }
    case 'delete-task':{
      const t=taskById(id);modal('删除这条待办？',`<p class="help-note">${esc(t.title)}${t.completedAt?'：删除将移除对应完成统计。':''}可以撤销本次删除。</p><div class="modal-actions"><button class="secondary" data-action="close-modal">取消</button><button class="danger" data-action="confirm-delete-task" data-id="${id}">删除待办</button></div>`);break;
    }
    case 'confirm-delete-task':{const index=state.tasks.findIndex(t=>t.id===id),t=state.tasks[index];state.tasks.splice(index,1);closeModal();markSaved();toast('待办已删除',()=>{state.tasks.splice(index,0,t);markSaved();});break;}
    case 'add-goal':goalForm();break;
    case 'edit-goal':goalForm(id);break;
    case 'goal-detail':goalDetail(id);break;
    case 'add-entry':entryForm(id);break;
    case 'edit-entry':{const e=state.entries.find(e=>e.id===id);entryForm(e.goalId,id);break;}
    case 'delete-entry':{
      const e=state.entries.find(e=>e.id===id);modal('删除这笔流水？',`<p class="help-note">${esc(e.note||'流水')} · ${money(e.amount)}。余额和期间统计将重新计算，删除后可撤销。</p><div class="modal-actions"><button class="secondary" data-action="goal-detail" data-id="${e.goalId}">返回</button><button class="danger" data-action="confirm-delete-entry" data-id="${id}">删除流水</button></div>`);break;
    }
    case 'confirm-delete-entry':{
      const index=state.entries.findIndex(e=>e.id===id),e=state.entries[index];if(balance(e.goalId)-(e.kind==='deposit'?e.amount:-e.amount)<0){toast('删除会导致余额小于零，请先纠正相关取出记录');break;}
      const oldAttained=goalById(e.goalId).attainedAt;state.entries.splice(index,1);refreshAttainment(e.goalId);goalDetail(e.goalId);toast('流水已删除',()=>{state.entries.splice(index,0,e);goalById(e.goalId).attainedAt=oldAttained;markSaved();});break;
    }
    case 'complete-goal':{
      const g=goalById(id);if(g.completedAt){const old=g.completedAt;g.completedAt=null;closeModal();markSaved();toast('计划已恢复进行中',()=>{g.completedAt=old;markSaved();});}
      else if(balance(id)<g.target)modal('尚未达标，仍要完成？',`<p class="help-note">${esc(g.title)}还差 ${money(g.target-balance(id))}。你可以提前完成计划；这不会产生取出流水。</p><div class="modal-actions"><button class="secondary" data-action="goal-detail" data-id="${id}">继续攒钱</button><button class="primary" data-action="confirm-complete-goal" data-id="${id}">确认完成</button></div>`);
      else finishGoal(id,rect);break;
    }
    case 'confirm-complete-goal':finishGoal(id,rect);break;
    case 'archive-goal':{const g=goalById(id);g.archived=!g.archived;closeModal();markSaved();toast(g.archived?'计划已归档，余额和历史保留':'已取消归档',()=>{g.archived=!g.archived;markSaved();});break;}
    case 'close-modal':closeModal();break;
    case 'undo':{const undo=toastUndo;toastUndo=null;if(undo)undo();toast('已撤销');break;}
    case 'dismiss-toast':$('#toast-root').innerHTML='';break;
    case 'save-settings':state.prefs=clone(draftPrefs());ui.draft=null;ui.dirty=false;render();toast('设置已保存（原型演示）');break;
    case 'discard-settings':ui.draft=null;ui.dirty=false;render();break;
    case 'reset-position':delete ui.positions[key];toast('这张卡片的位置已恢复');break;
    case 'preview-celebration':celebrate(rect,true,true);toast(draftPrefs().celebration?'完成时的无声庆祝预览':'庆祝动画已关闭，仅显示完成反馈');break;
    case 'export':exportData();break;
    case 'restore-preview':restorePreview();break;
    case 'restore-merge':{const data=seed();for(const k of ['tasks','goals','entries'])for(const item of data[k])if(!state[k].some(x=>x.id===item.id))state[k].push(item);closeModal();render();toast('已合并示例备份，现有 ID 未被重复累计');break;}
    case 'restore-replace-confirm':modal('确认替换全部演示数据？',`<p class="help-note">你在原型中新增或修改的内容将被初始示例替换。真实应用会先自动备份。此操作不触及个人文件。</p><div class="modal-actions"><button class="secondary" data-action="close-modal">取消</button><button class="danger" data-action="restore-replace">确认替换示例</button></div>`);break;
    case 'restore-replace':{const old=clone(state),prefs=state.prefs;state=seed();state.prefs=prefs;closeModal();render();toast('示例数据已替换',()=>{state=old;render();});break;}
    case 'future-sync':ui.future=true;ui.syncState='signedout';navigate('sync');break;
    case 'resolve-conflict':ui.syncState='synced';render();toast(`模拟已选择${b.dataset.choice}，未修改真实数据`);break;
    case 'demo-signout':ui.syncState='signedout';render();toast(`退出登录预览：${b.dataset.choice}，不执行删除`);break;
  }
});
document.addEventListener('submit',event=>{
  const form=event.target;if(!['task-form','goal-form','entry-form'].includes(form.id))return;event.preventDefault();
  const fields=Object.fromEntries(new FormData(form));const error=message=>{$('.form-error',form).textContent=message;};
  if(form.id==='task-form'){
    if(!fields.title.trim())return error('请输入事项名称。');
    if(fields.remind&&new Date(fields.remind)<=new Date())return error('提醒时间需要晚于当前时间。');
    const id=form.dataset.id,t=id?taskById(id):{id:uid('t'),createdAt:new Date().toISOString(),completedAt:null};Object.assign(t,{title:fields.title.trim(),due:fields.due,remind:fields.remind});if(!id)state.tasks.push(t);closeModal();markSaved();toast(id?'待办已更新':'待办已添加');
  }
  if(form.id==='goal-form'){
    const target=Math.round(Number(fields.target)*100);if(!fields.title.trim())return error('请输入计划名称。');if(!Number.isSafeInteger(target)||target<=0)return error('请输入大于零的有效目标金额。');
    const id=form.dataset.id,g=id?goalById(id):{id:uid('g'),createdAt:new Date().toISOString(),completedAt:null,attainedAt:null,archived:false};Object.assign(g,{title:fields.title.trim(),target,due:fields.due});if(!id)state.goals.push(g);refreshAttainment(g.id);closeModal();markSaved();toast(id?'计划已更新':'计划已创建，记录第一笔存入吧');
  }
  if(form.id==='entry-form'){
    const amount=Math.round(Number(fields.amount)*100),id=form.dataset.id,goalId=form.dataset.goalId;
    if(!Number.isSafeInteger(amount)||amount<=0)return error('请输入大于零的有效金额。');
    if(fields.at>today())return error('发生日期不能晚于今天。');
    const old=id?state.entries.find(e=>e.id===id):null,oldEffect=old?(old.kind==='deposit'?old.amount:-old.amount):0,effect=fields.kind==='deposit'?amount:-amount;
    if(balance(goalId)-oldEffect+effect<0)return error(`取出或修改后余额不能小于零。当前余额 ${money(balance(goalId))}。`);
    const at=fields.at===today()?new Date().toISOString():new Date(fields.at+'T12:00:00').toISOString();
    const entry={id:id||uid('e'),goalId,kind:fields.kind,amount,at,note:fields.note.trim()};if(old)Object.assign(old,entry);else state.entries.push(entry);const wasAttained=!!goalById(goalId).attainedAt;refreshAttainment(goalId);goalDetail(goalId);toast(!wasAttained&&goalById(goalId).attainedAt?'金额已达标！准备好了再确认完成计划。':'流水已保存，余额与统计已更新');
  }
});
document.addEventListener('change',event=>{
  const el=event.target;
  if(el.dataset.prefInput){ui.draft=ui.draft||clone(state.prefs);ui.draft[el.dataset.prefInput]=el.value;ui.dirty=true;render();}
  if(el.hasAttribute('data-setting-input')){ui.draft=ui.draft||clone(state.prefs);ui.dirty=true;const footer=$('.center-status');if(footer)footer.outerHTML=statusFooter(true);}
  if(el.dataset.custom){const a=el.dataset.custom==='start'?el.value:ui.rangeStart,b=el.dataset.custom==='end'?el.value:ui.rangeEnd;if(!a||!b||a>b){toast('开始日期不能晚于结束日期');el.value=el.dataset.custom==='start'?ui.rangeStart:ui.rangeEnd;return;}ui.rangeStart=a;ui.rangeEnd=b;render();}
});
let draggingId=null;
document.addEventListener('dragstart',event=>{const el=event.target.closest('[data-drag-id]');if(!el)return;draggingId=el.dataset.dragId;event.dataTransfer.setData('text/plain',draggingId);event.dataTransfer.effectAllowed='move';el.closest('.todo-row').classList.add('dragging');});
document.addEventListener('dragover',event=>{if(draggingId&&event.target.closest('[data-task-id]'))event.preventDefault();});
document.addEventListener('drop',event=>{const row=event.target.closest('[data-task-id]');if(!row||!draggingId)return;event.preventDefault();const from=state.tasks.findIndex(t=>t.id===draggingId),to=state.tasks.findIndex(t=>t.id===row.dataset.taskId);if(from!==to&&from>=0&&to>=0){const [t]=state.tasks.splice(from,1);state.tasks.splice(to,0,t);markSaved();toast('待办顺序已更新');}draggingId=null;});
document.addEventListener('dragend',()=>{draggingId=null;$$('.dragging').forEach(e=>e.classList.remove('dragging'));});
document.addEventListener('keydown',event=>{
  if(event.key==='Escape')closeModal();
  const grip=event.target.closest('[data-drag-id]');
  if(grip&&['ArrowUp','ArrowDown'].includes(event.key)){event.preventDefault();const id=grip.dataset.dragId,list=activeTasks(),i=list.findIndex(t=>t.id===id),j=i+(event.key==='ArrowUp'?-1:1);if(j>=0&&j<list.length){const a=state.tasks.indexOf(list[i]),b=state.tasks.indexOf(list[j]);[state.tasks[a],state.tasks[b]]=[state.tasks[b],state.tasks[a]];render();$(`[data-drag-id="${id}"]`)?.focus();}}
  const dialog=$('.modal');if(dialog&&event.key==='Tab'){const focusable=$$('button:not(:disabled),input,select,textarea,[tabindex="0"]',dialog),first=focusable[0],last=focusable.at(-1);if(event.shiftKey&&document.activeElement===first){event.preventDefault();last.focus();}else if(!event.shiftKey&&document.activeElement===last){event.preventDefault();first.focus();}}
});
let moving=null;
document.addEventListener('pointerdown',event=>{const header=event.target.closest('[data-move-widget]');if(!header||event.button!==0)return;const key=header.dataset.moveWidget;if(state.prefs[`${key}Lock`])return;const card=header.closest('.widget'),position=ui.positions[key]||{x:0,y:0};moving={header,card,key,startX:event.clientX,startY:event.clientY,x:position.x,y:position.y};header.setPointerCapture(event.pointerId);header.style.cursor='grabbing';});
document.addEventListener('pointermove',event=>{if(!moving)return;const {card,startX,startY,x,y}=moving;const dx=Math.max(-100,Math.min(100,x+event.clientX-startX)),dy=Math.max(-18,Math.min(18,y+event.clientY-startY));card.style.transform=`translate(${dx}px,${dy}px)`;ui.positions[moving.key]={x:dx,y:dy};});
document.addEventListener('pointerup',()=>{if(moving){moving.header.style.cursor='grab';moving=null;}});
render();
