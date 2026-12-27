# 从一组测量值到最小二乘

**我问**　能用同一组数据讲清均值、线性拟合和误差吗？还想知道遇到异常值时怎么办。

**回答**　先看 [课程讲义](https://example.org/notes) 中的 $y_i=ax_i+b$，再把 \(r_i=y_i-\hat y_i\) 叫作残差。推导也可以参考 [附录](https://example.org/appendix)。

## 1. 先把数据画成表

| 观测 | $x_i$ | \(y_i\) | $|r_i|$ | 备注 |
| :--- | ---: | ---: | :---: | :--- |
| **A** | 0 | 1 | $\frac{1}{6}$ | 起点<br>使用原值 |
| B | 1 | 3 | $1/3$ | ~旧值~ **已复核** |
| C | 2 | 4 | $1/6$ | `FLAG` \| 对照 |

\[
\boxed{\text{均值}=\frac{\text{观测总和}}{\text{样本数}}=\frac83}
\]

$$\bar x=\frac{1}{n}\sum_{i=1}^n x_i,\qquad s=\sqrt{\frac{\sum_{i=1}^n(x_i-\bar x)^2}{n-1}}$$

> **注意**　这里的 $n-1$ 是样本方差的分母。
>
> - 缺失值不能直接当作零。
> - 单位换算后再比较。

## 2. 矩阵和多行推导

\[
X=\begin{bmatrix}1&0\\1&1\\1&2\end{bmatrix},\quad
y=\begin{pmatrix}1\\3\\4\end{pmatrix},\quad
X^\top X=\begin{bmatrix}3&3\\3&5\end{bmatrix}
\]

$$
\begin{aligned}
L(\beta)&=\lVert X\beta-y\rVert_2^2\\
&=\beta^\top X^\top X\beta-2y^\top X\beta+y^\top y\\
\nabla L&=2X^\top(X\beta-y)
\end{aligned}
$$

\[
\hat{\beta}=(X^\top X)^{-1}X^\top y=\begin{pmatrix}\frac76\\[4pt]\frac32\end{pmatrix}
\]

### 预测值 \( \hat y \) 与误差

| 系数 | 估计 | 意义 |
| :-- | :--: | --: |
| 截距 | $\frac{7}{6}$ | $x=0$ 时的预测值 |
| 斜率 | $\frac{3}{2}$ | 每单位变化量 |
| 误差 | $\left|r_i\right|$ | 看绝对值 |
| 均值 | $\frac{\text{总和}}{n}$ | 每次观测等权 |
| 范数 | $\|r\|_2$ | $\sqrt{\frac16}$ |

---

**我追问**　如果有离群值，怎样降低它的影响？

## 3. 用分段函数减小极端误差的影响

\[
\rho_\delta(r)=\begin{cases}
\frac12 r^2 & |r|\leq\delta \quad \text{小误差}\\
\delta(|r|-\frac12\delta) & |r|>\delta\quad\text{大误差}
\end{cases}
\]

$$\text{平均绝对误差}=\frac{1}{n}\sum_{i=1}^{n}|r_i|$$

1. 先拟合直线。
   - [x] 记录残差。
   - [ ] 比较阈值 $\delta=1$ 与 $\delta=2$。
2. 再比较两个损失函数。

| $r$ | -5 | -4 | -3 | -2 | -1 | 0 | 1 | 2 | 3 | 4 | 5 |
| --- | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: |
| 平方误差 | 25 | 16 | 9 | 4 | 1 | 0 | 1 | 4 | 9 | 16 | 25 |
| 绝对误差 | 5 | 4 | 3 | 2 | 1 | 0 | 1 | 2 | 3 | 4 | 5 |

## 4. 概率、积分与极限

$$p(x|\mu,\sigma)=\frac{1}{\sqrt{2\pi\sigma^2}}\exp\left(-\frac{(x-\mu)^2}{2\sigma^2}\right)$$

\[
\int_{-\infty}^{+\infty} e^{-x^2}\,dx=\sqrt{\pi},\quad
\lim_{n\to\infty}\left(1+\frac{1}{n}\right)^n=e
\]

$$\mathbb{E}[X]=\sum_{k=0}^n k\binom nk p^k(1-p)^{n-k}=np$$

$$\underbrace{a+b}_{s}+\overbrace{c+d}^{t}=s+t,\quad \vec v\cdot\vec w=\sum_{i=1}^d v_iw_i$$

## 5. 代码与格式边界

行内代码 `x | y`、`\(a+b\)` 和 `$HOME` 要保留原样。**加粗**、*斜体*、~~删除~~、H<sub>2</sub>O 与 m<sup>2</sup>。

~~~python
def loss(x, y):
    # 保留 $x$、\[\]、** 和 |
    return sum((a-b)**2 for a, b in zip(x, y))
~~~

| 名称 | 写法 | 说明 |
| --- | :---: | --- |
| 或 | `a \| b` | A \| B |
| 条件概率 | $P(A|B)$ | 分母 $P(B)>0$ |
| 拆行 | 一行<br/>二行 | **两行** |

课件来源：第3章动态规划.pptx。
