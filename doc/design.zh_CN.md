# qubit-value 架构与 Wire 设计

[English version](design.md) · [README](../README.zh_CN.md) · [用户手册](user_guide.zh_CN.md) · [API 文档](https://docs.rs/qubit-value)

本文记录 `qubit-value` ^0.15 的架构边界与兼容性规则，面向本 crate 的维护者，以及基于这套
值模型设计协议或下游 crate 的开发者。

<a id="scope"></a>
## 范围

`qubit-value` 是供上层 key-value 系统复用的类型化运行时值层，承担四项职责：

- 表示单个类型化标量、同类型集合，以及两种形态之间的明确区别；
- 提供严格读取和按需启用的策略化转换；
- 为所有支持的运行时类型定义语义相等与 hash 规则；
- 将运行时值适配为有损的自然 JSON，或保留类型的 Wire V1 格式。

属性名校验、schema、数据源加载、配置优先级、持久化、传输 framing 和分布式 identity 不属于
本 crate 的职责，应由下游系统处理。`NamedValue` 和 `NamedMultiValues` 只是轻量 name 包装，
不是通用 key-value 存储。

公共容器和适配器属于稳定 API；私有存储 enum 与序列化 helper 是实现细节，只要可观察行为
保持不变，就可以调整其内部组织。

<a id="type-model"></a>
## 类型模型

这套模型有两个彼此独立的维度：运行时 `DataType` 与值的形态。二者分离后，集合长度或 JSON
语法就不会悄悄改变调用方契约。

| 公共类型 | 职责 | 形态 |
| --- | --- | --- |
| `Value` | 持有一个具体类型的 payload，或 `Unset(DataType)` | 标量 |
| `MultiValues` | 持有一个同类型 vector，或未设置的元素类型 | 集合 |
| `ValueContainer` | 包装 `Scalar(Value)` 或 `Collection(MultiValues)` | 显式 union |
| `NamedValue` | 将 name 与 `Value` 关联 | 具名标量 |
| `NamedMultiValues` | 将 name 与 `MultiValues` 关联 | 具名集合 |

内部封闭的 value table 统一映射 25 个 `DataType` 变体、Rust 存储类型、feature gate、自然
JSON 类别和稳定的 Wire V1 tag。标量与集合表示、构造函数、借用投影、identity 逻辑和 Wire
DTO 都由该表驱动，因此两组容器能够保持一致，而生成的存储 enum 不需要公开。

`ValueContainer` 从不推断形态。标量 `Int32(42)`、单元素 `Int32` 集合、空 `Int32` 集合和未
设置的 `Int32` 集合是四种不同状态。

<a id="ownership-and-borrowed-views"></a>
## 所有权与借用视图

`Value`、`MultiValues` 和 `ValueContainer` 持有 payload 的所有权，并通过稳定方法隐藏私有
表示。克隆这些类型时，字符串、map、JSON tree 和集合 vector 等 owned payload 也会被克隆。

`Value::view()` 和 `MultiValues::view()` 分别返回 `ValueRef<'_>` 和
`MultiValuesRef<'_>`。这两个 `non_exhaustive` enum 提供语义化变体，同时从源对象借用非
copy payload。可复制的标量按值投影；字符串、大值、map、JSON tree 和集合 slice 继续保持
借用。由于借用视图未来可以扩展，下游 match 必须保留 wildcard 分支。

两个视图及 owned-to-borrowed 分派都由封闭的 value table 生成。`MultiValuesRef` 提供
`data_type`、`len`、`is_empty` 和按索引读取的 `get`，直接返回 `ValueRef`，不构造临时标量容器。
启用 `converter` 时，`DataConverter` 可直接接收 `ValueRef`。配置 Serde visitor 因而能保留原始
数值类型并借用原生集合，无需先物化一棵自然 JSON tree。

Wire 层同样明确区分所有权：

| 适配器 | 所有权 | 用途 |
| --- | --- | --- |
| `ValueWireV1` | 持有完整的带版本 envelope | 存储或传输完整 Wire 值 |
| `ValueWirePayloadV1` | 持有不带版本的 typed shape | 嵌入由外层协议管理版本的文档 |
| `ValueWireRefV1<'a>` | 借用完整 envelope 的 payload | 不克隆运行时值直接编码 |
| `ValueWirePayloadRefV1<'a>` | 借用不带版本的 payload | 不克隆地嵌入和编码 |

借用 Wire 构造函数可能失败。它们在暴露可序列化视图前，会检查 JSON 无法表达的约束，包括
非有限浮点数和超出范围的 `BigDecimal` scale。借用适配器的生命周期不能超过源运行时值。

<a id="value-semantics"></a>
## 值语义

Unset 表示带类型的缺失，而不是无类型的 null。`Value::new_unset(T)` 和
`MultiValues::new_unset(T)` 会保留 `T`，使 schema-aware 调用方能在具体 payload 尚未出现时
继续保有声明类型。

以下状态刻意保持不同：

| 状态 | 含义 |
| --- | --- |
| `Value::new_unset(DataType::Json)` | 没有标量值；声明类型为 `Json` |
| `MultiValues::new_unset(DataType::String)` | 没有集合；声明元素类型为 `String` |
| `MultiValues::String(Vec::new())` | 已存在的、同类型的空集合 |
| `Value::Json(serde_json::Value::Null)` | 具体 JSON 标量，其 payload 为 JSON `null` |

严格 getter 要求存储变体与请求的 Rust 类型一致，只会报告结构化 missing 状态或
`TypeMismatch`，不会隐式转换。只有启用 `converter` 后才提供转换方法，具体策略与资源记账
委托给 `qubit-datatype`。

默认值的适用范围保持收敛。严格 `get_or` 只在 unset 值的声明类型与请求的 Rust 类型一致时
使用默认值；当所选转换策略把源值判定为 missing 时，转换类 default API 也可以使用默认值。
除非具体 API 明确定义，否则空的具体集合、类型不匹配和普通非法转换都不会被静默替换。

`set` 替换当前标量或整个集合。`MultiValues::add` 可能失败，因为新增值必须与已有元素类型
一致。访问、转换和 Wire 序列化始终独立于元素数量保留形态。

<a id="identity-and-hashing"></a>
## Identity 与 Hash

`Value`、`MultiValues` 和 `ValueContainer` 共用一套相等与 hash 语义：

- 运行时变体以及标量/集合形态参与 identity；
- 集合顺序和长度参与 identity；
- `+0.0` 与 `-0.0` 视为同一浮点 identity，所有 NaN bit pattern 也规范化为同一 identity，
  从而维持 `Eq` 与 `Hash` 的一致性；
- `BigDecimal` hash 会规范化 coefficient 末尾的零与 effective scale，以匹配数值相等；
- `StringMap` 和 JSON object identity 不依赖 map 的迭代顺序；
- JSON array 的顺序仍然有意义。

`Value::numeric_cmp` 可以比较不同数值运行时变体的数学值，但不会改变 `PartialEq` 的
identity 语义：例如，`Int32(1)` 与 `Int64(1)` 在 `NumericComparisonPolicy::Exact` 下比较相等，
作为 `Value` 却仍然不同。它适用于元数据筛选等明确的比较操作，不能替代身份或 hash 语义。调用方
必须限定操作数为具体数值，并处理 `NumericComparisonError`；unset 不代表零。`Approximate` 在
有限浮点参与时可能将混合表示投影到 `f64`，结果因此依赖比较对象且不满足传递性，不能用于定义
排序、分组或有序集合键。

数值比较独立于转换，`ConversionLimits` 和 `ConversionSession` 不会限制比较过程。
固定宽度数值的比较无需堆分配；部分大数比较路径可能复制系数，或构造精确的有理数、小数，
具体成本取决于操作数的表示。接收不可信输入时，应在输入边界约束大数系数的尺寸和 scale，
批量元数据过滤还需考虑多次比较的累计成本。详见
[底层比较契约](https://docs.rs/qubit-datatype/latest/qubit_datatype/numeric/struct.NumberRef.html#method.compare)。

JSON 相等与 hash 使用迭代遍历，避免递归调用。带 budget 的 hash API 会在 staged transaction
中预检查完整 JSON payload；若预算失败，调用方 hasher 与已提交 budget 都保持不变。

这种迭代遍历只适用于上述相等与 hash 操作，不代表整个值的生命周期都不递归。容器直接持有
`serde_json::Value` payload，其克隆、普通 `Debug` 格式化和析构仍沿用递归路径。解码 budget 约束使用它的
相关操作，不是对后续生命周期操作的通用栈安全保证。

`Hash` 输出只适用于进程内 Rust 集合，不能作为持久化 fingerprint、规范协议 digest 或分布式
缓存 key。具体结果可能随 hasher、target、依赖版本、feature 或 crate 实现变化。

<a id="natural-json-and-wire-json"></a>
## 自然 JSON 与 Wire JSON

自然 JSON 和 Wire JSON 面向不同的边界问题。

| 属性 | 自然 JSON | Wire V1 JSON |
| --- | --- | --- |
| 首要目标 | 与普通 JSON 消费方互操作 | 恢复运行时类型和形态 |
| 类型 tag | 省略 | 保留 |
| 标量/集合形态 | 具体集合输出数组；标量 `Json` 值可以是数组或对象 | 使用显式 `scalar` 或 `collection` tag |
| Unset | 投影为 JSON `null` | 保留 `Unset(DataType)` |
| Round trip | 刻意有损 | 在 V1 支持范围内保留类型和形态 |
| 入口 | `to_json_value*` | `ValueWire*V1` 与有界编解码 helper |

自然 JSON 将运行时值投影成 `serde_json::Value`。具体集合始终输出数组，标量 `Json` 值则可以输出数组或对象；
标量和集合的 unset 值均输出 JSON `null`。它按字典序输出字符串 map 和 JSON object 的 key；
同时拒绝非有限浮点，并对完整投影使用同一 conversion budget。JSON object 投影在每个 frame 的最终
map 中直接保存已完成子值，并在该层 frame 完成时排序。StringMap 投影先排序借用条目再填充输出 map，
因为在统一 `preserve_order` 配置下，填充后排序的基准出现了回退。仅凭 JSON 无法
恢复原整数宽度、区分 unset 与具体 JSON null，或恢复声明类型。

投影准备阶段借用源文本，完成准入后才分配最终 JSON string。整数和 Float64 的测量不需要临时堆字符串。
Float32 为保持现有十进制投影语义，目前会先生成临时 String。需要格式化的富类型缓存结果供最终投影复用，
使转换只记账一次。
准备失败不会产生可用的部分结果。这些优化保持原有自然 JSON 类别和资源限制。

Wire JSON 使用明确的版本、shape 和类型 tag。DTO 实现 `Serialize`，但刻意不实现通用
`Deserialize`。完整的不可信 JSON 文档必须通过有界 decode helper 读取；嵌入式 payload 应在
外层 decoder 的共享 session 中使用 `ValueWireV1Seed` 或 `ValueWirePayloadV1Seed`。

依赖 feature 统一启用 `serde_json/arbitrary_precision` 时，有界 helper 和
`JsonDecoder::decode_unique_*` 会保留原生数字事件；通用 Serde reader 可能把数字呈现为私有 map。
唯一键路径会构造中间树、按字面处理对象键，并使用配置的 depth budget，没有额外固定的 127 层
容器上限。中间树会增加内存开销，目标反序列化错误没有原始源码坐标。`NamedValue` 和
`NamedMultiValues` 仍实现通用 `Deserialize` 以便嵌入；只有公开 Wire DTO 不实现该 trait。

<a id="wire-v1-compatibility"></a>
## Wire V1 兼容性

<a id="wire-v1-rich-payloads"></a>
### 富类型 payload 格式

下表中的字符串和对象都是类型 tag 下的 **payload**。独立文档仍会将 typed value 放入带版本的
envelope；集合形态则在同一 tag 下使用 payload 数组。

| 类型 / tag | 格式与边界 | 代表性 payload |
| --- | --- | --- |
| `Int128` / `int128`、`UInt128` / `uint128`、`BigInteger` / `biginteger` | JSON 字符串中的规范十进制整数文本；不能有加号、多余前导零或负零。原生宽度类型还必须在自身范围内。 | `"123"` |
| `BigDecimal` / `bigdecimal` | 严格对象；`coefficient` 是规范十进制整数字符串，`scale` 是 `i64`，数值为 coefficient × 10^(-scale)。`abs(scale) ≤ 150000`。 | `{"coefficient":"1234500","scale":4}` 表示 `123.4500`。 |
| `Duration` / `duration` | 严格对象，`secs: u64` 且 `nanos < 1000000000`。 | `{"secs":1,"nanos":2}` |
| `Date` / `date` | `time` 的 `[year]-[month]-[day]` 规范输出；通过重新格式化解析结果检查规范性。 | `"2026-07-14"` |
| `Time` / `time` | `HH:mm:ss`；非零小数依据纳秒精度固定输出 3、6 或 9 位。 | `"01:02:03.120"` |
| `DateTime` / `datetime` | 完整日历年份、`T` 和 `Time` 格式；不带时区。可用年份范围由启用的 `time` 日期域决定。 | `"2026-07-14T01:02:03.120"` |
| `Instant` / `instant` | UTC，四位年份 `0000..9999`，大写 `Z`；小数采用相同的 3/6/9 位规则。 | `"2026-07-14T01:02:03.120Z"` |
| `Url` / `url` | 使用 `Url::as_str()` 的规范化文本；输入即使可解析，只要规范化后文本变化仍会被拒绝。 | `"https://example.com/path"` |

集合 adapter 会逐项反序列化 typed payload，并在请求下一项前立即验证或转换当前项。浮点集合
也会在请求下一个 typed 元素前检查当前值是否有限。这样可以移除整批中间 payload vector，
并在首个语义验证错误后停止读取 typed 尾项；它不改变
整份文档的语法预检查、输入预算或集合的接受范围。当某项语义非法且后续项另有结构错误时，
现在可能优先报告较早的语义错误。流式 deserializer 在失败时也可能少消费尾项；此前已记账的
预算不会回滚。

BigDecimal payload 保留 coefficient 和 scale 表示。`BigDecimal` identity/hash 对末尾零的归一化
不会改写 Wire payload。

<a id="temporal-v1-compatibility-and-migration"></a>
### Temporal V1 兼容与迁移

Time、DateTime 和 Instant 写入使用稳定的小数规则：整秒省略小数；其余值若纳秒可被 1,000,000
整除则输出 3 位，可被 1,000 整除则输出 6 位，否则输出 9 位。Reader 也接受基线候选曾写出的
精确最短小数拼写，并在下一次写入时规范化为稳定的 V1 拼写。其他非规范拼写仍会报错。由于运行时
无法在不归一化的前提下表示闰秒，解析前会拒绝闰秒。Instant 输入必须使用四位年份和大写 `Z`；偏移
形式和 UTC 年份越界都会返回解码错误。

Date 与 DateTime 使用当前 `time` crate 的日期域：默认年份范围为 -9999 至 9999；启用
`time/large-dates` 后为 -999999 至 999999。crate feature `large-dates` 会转发到该依赖
feature，依赖统一也可能启用它。命名 `all` 不包含此别名，而 Cargo
`--all-features` 会选择它。`[year]-[month]-[day]` 格式保留 crate 的符号和扩展年份
拼写，不会隐式放宽日期域。自然 JSON 属于展示投影，可格式化当前运行时支持的完整年份范围；日期时间分隔符
仍为空格，Instant 后缀仍为 ` UTC`。

迁移历史 temporal 文档时，使用基于旧提交
`709fb740044d326f77a58b2db4b9ccaf77910ff4` 的 reader 和旧 schema 定位原始字段。保留应用自有、带版本的
迁移清单，记录每份原始文档或字段及其位置。替换前先用新 reader 验证每个可精确表示的值。对默认日期
域之外的日期，可在最终消费程序启用 `qubit-value/large-dates`（它会转发到 `time/large-dates`），或确认依赖 feature 统一，再验证完整范围。命名 `all` 不会启用此别名，Cargo `--all-features` 会启用。Wire Instant 仍要求四位 UTC 年份。保留闰秒文本，或仅按明确的
应用规则转换。默认遇到无法精确导入的值时停止替换，并保留原数据，以便应用选择策略后重试。

独立 V1 文档包含数字 `version` 字段和一个 typed `value`；嵌入式 payload 只省略外层版本
字段。以下是有代表性的值：

```json
{"version":1,"value":{"scalar":{"int32":42}}}
{"version":1,"value":{"scalar":{"unset":"string"}}}
{"version":1,"value":{"collection":{"int32":[1,2]}}}
```

V1 拒绝旧的裸枚举表示，例如 `{"Int32":42}`。上方带版本 envelope 的对象是完整的独立
V1 文档；嵌入式 payload（例如 `{"scalar":{"int32":42}}`）仅可与 payload seed/DTO
配合使用，不能作为独立文档。独立文档缺少 `version` 字段时也无效。

Wire V1 只接受能由当前 `qubit-json` 严格数字模型恢复为相同
`serde_json::Number` 的运行时 JSON 数字：负整数必须适合 `i64`，非负整数必须适合
`u64`，小数或指数形式必须能转换为有限 `f64` 且不改变 Number equality。这同时保护 JSON
identity 和数值。依赖统一启用 `serde_json/arbitrary_precision` 时，`1.2500`、`1e1` 或
精度超出 `f64` 可保留范围的小数会在构造或序列化时被拒绝。错误不包含数字文本。Wire V1
不承诺保留输入 JSON 的数字词法；若 decoder 已将数字标准化，且满足同一规则，仍可进入 Wire。

这会收紧过去可成功序列化、但随后解码为不同数字 identity 的输入范围。已接受值的字节和
identity、V1 tag 与 schema 均不改变。需要精确宽整数或小数时，应使用显式的
`BigInteger`/`BigDecimal` 运行时类型；嵌套任意 JSON 数字可由应用 schema 约定为字符串。若应用
允许舍入，可在构造 Wire 数据前主动转换为标准有限 `f64`；库不会暗中执行有损转换。已经舍入的
历史数据无法从 Wire 表示恢复，必须从原始数据源重新导入。

JSON 的 envelope、具名包装类型，以及 `Duration` 和 `BigDecimal` 富类型 payload 都要求使用带
字段名的对象。以前可能被接受的数组记录形式现在会被拒绝。JSON 数组仍可用于集合 payload，
也仍是 `Json` 类型下的合法值。

V1 是封闭契约，以下各项属于兼容性不变量：

- 版本必须是 JSON number `1`；
- shape 必须且只能是一个 `scalar` 或 `collection` 变体；
- payload 必须且只能是一个已知的小写 V1 类型 tag；
- 未知字段、shape、tag，以及当前 feature 不支持的具体 payload 都会被拒绝；
- `Int128`、`UInt128` 和 `BigInteger` 使用 canonical 十进制文本；
- `BigDecimal` 使用有界 coefficient/scale 表示；
- `Duration` 使用秒和不足一秒的纳秒；
- 具体 `Instant` payload 使用 UTC 年份 `0..=9999`，与 V1 RFC3339 decoder 接受的四位年份一致；
- 浮点数必须有限；
- 在受支持的 canonical JSON 配置下，字符串 map key 和嵌套 JSON object key 按字典序输出。

嵌套的 `scalar`/`collection` shape 和小写类型 tag 都属于 V1 schema。已有 V1 tag、shape 或
payload 编码不得原地改义或扩展；新增运行时类型或不兼容表示时，必须定义新的 Wire 版本。

字节稳定性以固定 Wire 字段、shape、payload 表示及受支持的 `serde_json` 配置为前提；在此条件下，
仍保证 canonical 字段和 object key 顺序。Rust `Eq` 会归一化符号零和 `BigDecimal` 表示，而 Wire V1
会保留它们：相等的 `0.0` 与 `-0.0` 分别输出 `0.0` 与 `-0.0`；相等的 `BigDecimal` 值 `1.0` 与
`1.00` 分别输出 coefficient/scale `10`/`1` 与 `100`/`2`。因此，以 Wire 字节生成的摘要或缓存键
标识的是表示形式，Rust 判等的值仍可能得到不同结果。其他 Serde 格式可以承载这些 DTO，但其字节
表示不属于 V1 JSON 稳定性契约。

这条 Instant 规则收紧了编码接受范围：负年份或五位数年份过去可以编码，却无法由 V1 解码。此类
值仍可作为运行时值存在；跨越 V1 边界前，调用方应将其保留在内存中，或选择应用显式版本化的
表示。普通四位数年份的编码保持不变。

<a id="budget-and-preflight"></a>
## Budget 与 Preflight

Wire 处理将早期拒绝与权威记账分为两个阶段。

`ValueWireEncodePreflight` 在下游协议格式化 payload 或分配最终输出前执行保守的下界检查。
BigDecimal 系数以无需分配的下界计入字符串 payload，该估算可能小于精确十进制文本长度。
Canonical JSON 序列化会在创建 object 排序索引前先准入 object，因此因该 object 自身结构限额
而失败时不会产生这项分配。成功的 `check_value`、`check_values` 和 `check_container` 会累计到同一个 checker，
因此外层 object 可以让多个嵌入值共享预算。每次调用都具有原子性：失败时，node、payload byte
和 output byte counter 会恢复到调用前状态。

Preflight 不执行序列化、不保留排序 index，也不证明最终编码一定能通过。估算会刻意省略或少算
部分最终语法和格式化成本。最终 `JsonEncodeSession` 才是权威检查，会在编码期间校验结构
measurement 与实际输出字节。这些检查可以避免部分拒绝前工作，但不会让所有编码准备分配都受
output budget 限制。

四类 Wire DTO 和两种具名包装类型的显式限额 JSON vector 与 writer helper 都会在创建最终编码
session 前执行一次新的保守 payload preflight。最终 session 仍会权威检查完整 payload 或 envelope；
因此 preflight 可能依据下界估算提前拒绝，但通过 preflight 不保证编码成功，也不限制全部准备阶段分配。

三个 preflight counter 使用不同单位：`nodes` 统计 JSON value 节点，`payload_bytes` 统计解码后
字符串、key 和数字文本的字节（null 与 boolean 的 payload 为零），`output_bytes` 统计编码语法和
文本的输出下界。字符串和 key 使用 UTF-8 字节；字符串引号以及 object/array 的最少标点计入输出
下界。每个 key 的 UTF-8 文本计入累计 payload 字节，文本及两侧引号计入 output 下界，但 key
不增加 JSON value node。排序决定 canonical key 的顺序，并需要临时准备工作，但本身不会增加下界字节数。转义、外层 envelope 字段和富类型的精确格式化可能在后续增加字节，所以 preflight 通过不能替代最终检查。

`new_value_limits` 适用于由外层协议拥有 output budget 的场景。`new_u64_limits` 把下游的
`u64` profile 适配为原生 `usize`；在较窄 target 上，大于 `usize::MAX` 的限制会饱和，而不会
截断。

独立文档的默认 profile 同时把原始输入或输出限制为 1 MiB，并应用共享 value 限制：深度 64、
100,000 个 node、4,096 个 sequence item、4,096 个 map entry、256 KiB key、256 KiB string、
4,096 byte number text，以及 1 MiB value payload。应用可以传入更严格的 profile。嵌入式数据
应由外层协议持有一个 session，将 envelope 与 payload 的资源统一记账。

<a id="feature-matrix"></a>
## Feature Matrix

默认 feature 集为空。feature 决定哪些具体 payload 和 API 可以被物化，但所有 `DataType` 仍可
出现在 unset 声明中。

| Feature | 架构影响 |
| --- | --- |
| `converter` | 启用按策略转换标量和集合 |
| `time` | 物化 `Date`、`Time`、`DateTime` 和 `Instant` |
| `large-dates` | 转发到 `time/large-dates`；依赖 feature 统一也可能扩展 `Date` 和 `DateTime` 的日期域。Wire `Instant` 仍限于 UTC 年份 `0000..9999` |
| `big-integer` | 物化 `BigInteger` |
| `big-decimal` | 物化 `BigDecimal` 及其有界 Wire 表示 |
| `big-number` | 同时启用两个大数 feature 的兼容别名 |
| `url` | 物化 `Url` |
| `json` | 物化 `Json`，并启用有界 JSON Wire helper 和 preflight |
| `natural-json` | `converter` 加 `json` 的便捷别名；启用自然 JSON 投影 |
| `redact` | 启用按策略生成的脱敏视图 |
| `all` | 启用表中其余公共 feature 族，但不包含 `large-dates`；Cargo `--all-features` 会选择该 feature alias |

生产方和消费方交换具体的可选 payload 时，必须启用该类型所需的相同 feature。未启用对应
feature 的 decoder 会拒绝 payload，而不会强制转换成其他类型。受 feature 控制的 API 不应
隐式进入最小 feature 构建。

<a id="error-model"></a>
## 错误模型

错误按边界分层：

| 错误类型 | 边界 |
| --- | --- |
| `ValueError` | 严格读取、转换和自然 JSON 投影 |
| `ValueMissing` | `ValueError::Missing` 携带的类型化原因 |
| `ValueWireEncodeError` | V1 校验、预算、JSON 语法/序列化和 writer I/O |
| `ValueWireDecodeError` | 有界输入、JSON 语法/data、版本不支持和资源失败 |
| `MeasuredBudgetError<JsonResource, usize>` | 下游编码前直接执行的 preflight 拒绝 |

未设置存储、具体空集合、被转换策略判定为 missing、类型不匹配和非法转换保持可区分。集合
转换错误保留失败的源 index；自然 JSON 投影限额错误保留 data type、可选集合 index，以及
实际测得的资源信息。Duration 格式化在投影边界触发的预算失败使用
`ValueError::JsonProjectionLimit`，并保留原资源事实和集合 index；普通转换失败仍按原转换错误分类。

`ValueMissing` 使用私有字段保存事实，由 `ValueMissingReason` 分类，同时记录源类型、请求的
目标类型、可选源索引和原始转换错误。存储分类与转换来源彼此独立：unset 读取也可能携带原始
转换失败。调用方应使用 `is_defaultable_for_strict_read()` 或
`is_defaultable_for_conversion()` 决定是否回退，不能认为所有 missing 都允许默认值。
集合某项缺失，以及从具体空集合读取首项，都不允许回退。

Fallback 遵循以下真值表：

| 源状态 | 严格 `get_or*` | 转换 `to_*_or*` |
| --- | --- | --- |
| 声明类型匹配的未设置标量或集合 | 默认值 | 默认值 |
| 声明类型不匹配的未设置标量或集合 | `TypeMismatch`（不调用惰性默认回调） | 判定为可回退的 `Missing` 时使用默认值 |
| 具体空集合读取首项 | 错误 | 错误 |
| 策略判定为 missing 的标量 | 不适用 | 默认值 |
| 策略判定为 missing 的集合元素（包括第 0 项） | 错误 | 错误 |
| 普通转换错误或类型错误 | 错误 | 错误 |

Wire 解码有不同的诊断边界：

| 入口 | 诊断行为 |
| --- | --- |
| `ValueWireV1::decode_json_slice*` 有界 helper | 在版本分派前检查完整 JSON、唯一键和资源限额。不支持的 `u8` 版本返回 `ValueWireDecodeError::UnsupportedVersion`；语法和目标错误使用安全类别及元数据。唯一键中间树发现的目标错误没有源码位置，行列为零。 |
| `ValueWireV1Seed` | 使用通用流式 V1 envelope 契约。解码内层 envelope 时，畸形字段和值错误会替换为固定消息；不支持的版本保留版本诊断。有界 helper 的结构化版本分派保证不适用。 |
| 具名包装的 Serde 反序列化 | 内层 V1 envelope 使用 `ValueWireV1Seed`，因此会应用该替换。外层具名字段和名称错误遵循所提供 deserializer 的行为，可能包含输入派生文本。 |
| `ValueWirePayloadV1Seed` | 只解码不带版本的 payload，并保留所提供 deserializer 的错误语义，可能包含输入派生文本。 |
| `ValueWireV1` / `ValueWirePayloadV1` 的 Serde 序列化 | 序列化显式 DTO；运行时容器须先显式转换为 DTO。 |
| 外层 decoder、协议包装或 reader/writer I/O | 不在 envelope 替换保证范围内；遵循各自层的诊断行为和应用日志策略。 |

`Value` 和 `MultiValues` 不直接实现 Serde。需要带类型的 Wire 输出时，先将其转换为
`ValueWireV1` 或 `ValueWirePayloadV1`。需要自然 `serde_json::Value` 投影时，启用
`natural-json`，或同时启用 `converter` 和 `json`。资源预算独立限制输入和解码工作，不会净化诊断；`redact` feature 生成的是按策略处理的
值视图，不是任意错误的净化器。普通 `Debug` 格式化不会自动脱敏。`ValueError` 和 Wire 错误 enum 在需要允许未来增加诊断变体时使用
`non_exhaustive`，下游 match 因此必须有 fallback 分支。

`ValueWireDecodeError::InvalidJson` 携带 `ValueWireJsonError`，只保留 Serde 类别、行和列，不保留原始错误或输入。有界 JSON helper 会把实际解析或目标错误映射为类别和位置。`ValueWireV1Seed` 解码内层 V1 envelope 时，只有畸形字段和值错误会替换为固定消息；不支持的版本保留版本诊断。具名包装的外层字段和名称错误、通用 deserializer 错误及 I/O 来源遵循各自的错误行为，可能包含输入派生文本。
无法获得源码位置的目标反序列化失败使用零值。这会把载荷类型从
`serde_json::Error` 改为安全元数据；直接构造该变体或向下转型错误源的调用方需要迁移到这些访问器。

<a id="downstream-integration"></a>
## 下游集成

`rs-config` 使用 `ValueContainer` 保存属性 payload，使配置源和 reader 能够保留标量/集合
形态。值层严格读取使用 `StrictValueRead`；`Config::get` 仍是转换读取。
独立属性值使用 `ValueWireV1` 或 `ValueWireRefV1`。
完整配置编码前，同一个 `ValueWireEncodePreflight` 使用配置的 `u64` 限额 profile，为所有属性
累计保守费用。

`rs-metadata` 保存标量 `Value`，并把 `ValueWirePayloadV1`/
`ValueWirePayloadRefV1` 嵌入自己的带版本 metadata 和 filter 协议。decoder 使用
`ValueWirePayloadV1Seed`，让外层文档持有唯一 decode session；metadata 与 filter encoder
同样会在多个内部值之间复用一个 preflight checker。

Metadata 的 `get` 系列执行严格读取，`convert` 系列显式请求转换。两个下游都保留
`ValueError` 错误来源，并复用 `IntoValueDefault`；不能因为方法同名 `get` 就认为读取语义相同。

这些集成体现了预期分层：

1. 下游 crate 负责 name、领域规则、外层版本和完整请求预算；
2. `qubit-value` 负责 typed payload 校验、标量/集合语义和 V1 payload 编码；
3. `qubit-budget` 与 `qubit-json` 负责共享的有界 JSON 记账和 I/O。

`qubit-value` 的 CI 负责验证本 crate 的公共契约。直接消费端的集成由各下游 crate 自己的 CI
负责；本 crate 的必需检查不依赖固定的下游 revision。

<a id="evolution-rules"></a>
## 演进规则

后续变更应遵循以下规则：

1. 在兼容版本内保持公共方法签名和语义；使用 semver 检查及本 crate 的契约测试发现意外破坏。
   消费端的集成测试由下游仓库自己的 CI 负责。
2. 新增运行时类型时，通过中央 value table 同步更新两个 owned 容器、借用视图、转换行为、
   identity、自然 JSON、Wire 处理、feature 测试和文档。
3. 维持 `Eq`/`Hash` 一致性。即使具体 hash 输出不稳定，语义相等的变化仍属于可观察 API 变化。
4. 不得原地修改 V1 tag、shape 或 payload 表示；不兼容协议变更必须引入新版本。
5. 公共 Wire DTO 继续不实现通用 `Deserialize`；新增 decode 路径必须维持有界完整文档或共享
   session 记账。
6. Preflight 必须保持保守、可累计和单次调用原子性；最终 encoder 继续作为资源准入的事实来源。
7. 自然 JSON 应明确保持有损，并与 Wire 兼容性分离；不得在自然 JSON round trip 中推断运行时
   类型或形态。
8. 默认 feature 集保持最小；可选具体类型要求生产方和消费方明确约定 feature。
9. 默认资源 profile 和 canonical JSON 排序的变化属于兼容性敏感行为，需要 focused test 和
   release note。
10. 契约发生变化时，中英文 README、用户手册和设计文档必须同步保持语义一致。
11. Natural JSON 投影应由共享的有界性质检查器验证，并同时通过确定性 corpus 回归和
    baseline/unified 持续 fuzz 检查确定性、源值不变、限额单调性、集合形状及失败恢复。
12. JSON 根叶节点身份哈希应保留标签与载荷写入顺序回归；性能评估应并列测量根叶节点、
    浅层容器和嵌套容器，记录重复测量区间及环境噪声。只有分配证据稳定时才报告分配收益，
    不以有噪声的计时结果宣称加速。
