#!/usr/bin/env python3
"""把 exports/ 里的界面与标注稿合成一份可分享的 PDF 合集。
依赖：Pillow；macOS 自带中文字体（Hiragino Sans GB / Songti SC）。
"""
from io import BytesIO
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
EXP = ROOT / "exports"
OUT = EXP / "流转-Todo-UI设计稿.pdf"

PAPER = (244, 238, 227)
INK = (31, 42, 40)
MUTED = (117, 109, 97)
ORANGE = (230, 88, 47)
JADE = (47, 108, 93)
LINE = (226, 217, 202)
WHITE = (255, 253, 249)
TOTAL = 10

HEI = "/System/Library/Fonts/Hiragino Sans GB.ttc"
SONG = "/System/Library/Fonts/Supplemental/Songti.ttc"


def hei(size, bold=False):
    return ImageFont.truetype(HEI, size, index=2 if bold else 0)


def song(size, bold=True):
    return ImageFont.truetype(SONG, size, index=1 if bold else 0)


def text(draw, xy, s, font, fill=INK, anchor=None):
    draw.text(xy, s, font=font, fill=fill, anchor=anchor)


def brand(draw, x, y, size=34, color=INK):
    r = size * 0.3
    draw.rounded_rectangle((x, y, x + size, y + size), radius=r, fill=JADE)
    f = hei(int(size * 0.56), bold=True)
    draw.text((x + size / 2, y + size / 2 - 1), "流", font=f, fill=WHITE, anchor="mm")
    text(draw, (x + size + 12, y + size / 2 - 1), "流转", hei(int(size * 0.68), bold=True), color, "lm")


def wrap(draw, s, font, max_w):
    lines = []
    for para in s.split("\n"):
        cur = ""
        for ch in para:
            if draw.textlength(cur + ch, font=font) <= max_w:
                cur += ch
            else:
                lines.append(cur)
                cur = ch
        lines.append(cur)
    return lines


def rounded_image(path, width, height, radius=18, border=6):
    im = Image.open(path).convert("RGB")
    im = im.resize((width, height), Image.LANCZOS)
    im = im.convert("RGBA")
    mask = Image.new("L", (width, height), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, width - 1, height - 1), radius=radius, fill=255)
    im.putalpha(mask)
    out = Image.new("RGBA", (width + border * 2, height + border * 2), (0, 0, 0, 0))
    frame = Image.new("RGBA", (width + border * 2, height + border * 2), (0, 0, 0, 0))
    ImageDraw.Draw(frame).rounded_rectangle((0, 0, width + border * 2 - 1, height + border * 2 - 1), radius=radius + border, fill=(255, 253, 249, 255))
    out.alpha_composite(frame)
    out.alpha_composite(im, (border, border))
    return out


def paste_with_shadow(page, im, x, y, blur=26, offset=(0, 16), alpha=70):
    shadow = Image.new("RGBA", page.size, (0, 0, 0, 0))
    sh = Image.new("RGBA", im.size, (16, 28, 24, alpha))
    shadow.paste(sh, (x + offset[0], y + offset[1]), im.split()[3])
    shadow = shadow.filter(ImageFilter.GaussianBlur(blur))
    page.alpha_composite(shadow)
    page.alpha_composite(im, (x, y))


def framed_page(title, subtitle, img_name, page_no, total=TOTAL, note=None):
    W, H = 1760, 1300
    page = Image.new("RGBA", (W, H), PAPER + (255,))
    draw = ImageDraw.Draw(page)
    brand(draw, 64, 36, 32)
    text(draw, (64, 82), title, song(44), INK)
    text(draw, (64 + draw.textlength(title, font=song(44)) + 22, 102), subtitle, hei(19), MUTED)
    text(draw, (W - 64, 52), f"流转 · UI 设计稿   {page_no:02d} / {total:02d}", hei(18), MUTED, "ra")
    # thin rule
    draw.line((64, 146, W - 64, 146), fill=LINE, width=2)
    im = rounded_image(EXP / img_name, 1632, 1020, radius=18, border=6)
    y = 160
    paste_with_shadow(page, im, 58, y, blur=22, offset=(0, 12), alpha=55)
    if note:
        text(draw, (64, 1240), note, hei(18), MUTED)
    text(draw, (W - 64, 1240), "可点击原型：html/liuzhuan-prototype.html（建议 Chrome / Edge）", hei(17), MUTED, "ra")
    return page.convert("RGB")


def grid_page(title, subtitle, cells, page_no, total=TOTAL):
    """cells: list of (label, img_name)；2×2。"""
    W, H = 1760, 1300
    page = Image.new("RGBA", (W, H), PAPER + (255,))
    draw = ImageDraw.Draw(page)
    brand(draw, 64, 36, 32)
    text(draw, (64, 82), title, song(38), INK)
    text(draw, (64 + draw.textlength(title, font=song(38)) + 22, 98), subtitle, hei(18), MUTED)
    text(draw, (W - 64, 52), f"流转 · UI 设计稿   {page_no:02d} / {total:02d}", hei(18), MUTED, "ra")
    draw.line((64, 142, W - 64, 142), fill=LINE, width=2)
    positions = [(64, 160), (896, 160), (64, 700), (896, 700)]
    for (label, img_name), (x, y) in zip(cells, positions):
        text(draw, (x + 4, y), label, hei(20, bold=True), INK)
        im = rounded_image(EXP / img_name, 800, 500, radius=14, border=5)
        paste_with_shadow(page, im, x - 5, y + 30, blur=16, offset=(0, 8), alpha=50)
    text(draw, (64, 1248), "所有截图均为原型真实状态；演示时钟固定为 2025-10-24 10:45。", hei(17), MUTED)
    text(draw, (W - 64, 1248), "可点击原型：html/liuzhuan-prototype.html", hei(17), MUTED, "ra")
    return page.convert("RGB")


def make_cover(total=TOTAL):
    W, H = 1600, 1000
    page = Image.new("RGBA", (W, H), PAPER + (255,))
    # soft decorative blobs
    deco = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(deco)
    d.ellipse((1020, -260, 1900, 520), fill=(47, 108, 93, 42))
    d.ellipse((1180, 520, 1800, 1180), fill=(230, 88, 47, 36))
    d.ellipse((-260, 700, 420, 1320), fill=(47, 108, 93, 26))
    deco = deco.filter(ImageFilter.GaussianBlur(70))
    page.alpha_composite(deco)
    # faint paper grid
    grid = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    gd = ImageDraw.Draw(grid)
    for x in range(0, W, 44):
        gd.line((x, 0, x, H), fill=(31, 42, 40, 8), width=1)
    for y in range(0, H, 44):
        gd.line((0, y, W, y), fill=(31, 42, 40, 8), width=1)
    page.alpha_composite(grid)

    draw = ImageDraw.Draw(page)
    brand(draw, 76, 62, 38)
    text(draw, (196, 82), "销售流程待办 · Windows 客户端 · UI 设计稿", hei(19), MUTED, "lm")
    text(draw, (1524, 82), "v2 · 桌面卡片 / 托盘卡片", hei(18), MUTED, "rm")

    # headline
    text(draw, (76, 186), "点一下，", song(84), INK)
    text(draw, (76, 292), "就知道下一步。", song(84), INK)
    # orange underline accent
    draw.rounded_rectangle((80, 408, 364, 416), radius=4, fill=ORANGE)

    body_font = hei(23)
    lines = wrap(draw, "给销售用的懒人 todo：流程由你自己定义，\n平时只打开「今天」，点一下大圆圈就完成当前节点，\n自动进入下一步、按下一步的时长重新计时。", body_font, 610)
    for i, line in enumerate(lines):
        text(draw, (80, 446 + i * 38), line, body_font, (78, 73, 65))

    bullets = [
        ("01", "自定义流程", "步骤、顺序、每一步给多久，都由你定"),
        ("02", "一键流转", "点圆圈完成 → 自动进入下一步并重新计时"),
        ("03", "桌面待办卡片", "钉在桌面，按优先级看今天，点圆圈完成"),
        ("04", "托盘待办卡片", "单击托盘弹出卡片，点完成、双击打开"),
        ("05", "晨间简报 + 提醒", "开机告诉你今天走到哪、该推进什么"),
    ]
    by = 590
    for num, title, desc in bullets:
        draw.rounded_rectangle((80, by, 116, by + 30), radius=9, fill=(31, 42, 40))
        text(draw, (98, by + 14), num, hei(16, bold=True), WHITE, "mm")
        text(draw, (132, by + 14), title, hei(21, bold=True), INK, "lm")
        text(draw, (320, by + 15), desc, hei(19), MUTED, "lm")
        by += 50

    # screenshot card on the right
    im = rounded_image(EXP / "01-today-clean.png", 800, 500, radius=20, border=6)
    paste_with_shadow(page, im, 708, 196, blur=34, offset=(0, 24), alpha=80)
    # floating badge
    badge_text = "可点击原型已附：54 项交互检查通过"
    badge_font = hei(18)
    measure = ImageDraw.Draw(Image.new("RGBA", (10, 10)))
    badge_w = int(48 + measure.textlength(badge_text, font=badge_font) + 26)
    badge = Image.new("RGBA", (badge_w, 56), (0, 0, 0, 0))
    bd = ImageDraw.Draw(badge)
    bd.rounded_rectangle((0, 0, badge_w - 1, 55), radius=28, fill=(31, 42, 40, 246))
    bd.ellipse((22, 21, 34, 33), fill=(116, 200, 164))
    bd.text((48, 27), badge_text, font=badge_font, fill=WHITE, anchor="lm")
    paste_with_shadow(page, badge, 744, 132, blur=18, offset=(0, 10), alpha=60)

    # mini legend under screenshot
    text(draw, (724, 770), "「今天」页：桌面卡片钉在左侧，最急的任务放大置顶；第 8–10 页是桌面与托盘卡片。", hei(17), MUTED)
    text(draw, (724, 802), "交付内含 17 张 PNG 状态图 + 4 张虚线交互标注稿 + 单文件可点击 HTML。", hei(17), MUTED)

    draw.line((76, 880, W - 76, 880), fill=LINE, width=2)
    text(draw, (76, 910), "正式客户端：Rust + Windows 桌面（建议 Tauri 2 + SQLite + 原生托盘/通知/开机自启）", hei(18), INK)
    text(draw, (76, 942), "本文件为 UI 设计稿合集；可点击原型见 html/liuzhuan-prototype.html，按钮逻辑与动效说明见 README.md。", hei(17), MUTED)
    # page chip
    chip = f"封面  ·  1 / {total}"
    cw = draw.textlength(chip, font=hei(17)) + 32
    draw.rounded_rectangle((W - 76 - cw, 900, W - 76, 934), radius=17, fill=(255, 253, 249), outline=LINE, width=1)
    text(draw, (W - 76 - cw / 2, 917), chip, hei(17), MUTED, "mm")
    return page.convert("RGB")


def main():
    pages = []
    pages.append(make_cover())

    # full-bleed annotated pages keep every label crisp
    pages.append(Image.open(EXP / "02-today-annotated.png").convert("RGB"))
    pages.append(framed_page(
        "今天：打开就知道现在做什么",
        "最急任务自动置顶并放大 · 下一步预告 · 超时置顶 · 提醒混排 · 底部一句话添加",
        "01-today-clean.png", 3))
    pages.append(framed_page(
        "点一下大圆圈之后",
        "自动进入下一步并按默认时长重算到期时间 · 卡片重排 · 6 秒撤销",
        "03-after-click.png", 4))
    pages.append(Image.open(EXP / "05-flow-editor-annotated.png").convert("RGB"))
    pages.append(framed_page(
        "流程：一张有序步骤清单就是流程",
        "改顺序 = 改下一步 · 每步设默认时长 · 编辑只影响以后新建的任务",
        "04-flow-list.png", 6))
    pages.append(grid_page(
        "补充状态：添加、通知、托盘与归档",
        "添加弹窗 / 系统通知预览 / 关闭到托盘 / 走完整个流程",
        [
            ("添加：标题 + 流程/提醒二选一", "09-add-task.png"),
            ("系统通知：每天第一次打开时的晨间简报", "08-notification.png"),
            ("关闭到托盘：桌面卡片还在，计时继续", "11-close-to-tray.png"),
            ("走完最后一步：归档到「全部 → 已完成」", "12-after-complete-flow.png"),
        ], 7))
    pages.append(Image.open(EXP / "14-desktop-card-annotated.png").convert("RGB"))
    pages.append(grid_page(
        "桌面卡片 & 托盘卡片",
        "桌面卡片按优先级常驻；单击托盘弹出待办卡片，点圆圈完成，双击卡片打开主程序",
        [
            ("桌面卡片：钉在桌面左侧，按优先级排今天", "13-desktop-card.png"),
            ("主窗口打开时，卡片仍在左侧、窗口让位", "01-today-clean.png"),
            ("托盘卡片：单击托盘图标弹出，点圆圈直接完成", "15-tray-card.png"),
            ("托盘里点一下：自动流转、重排，6 秒撤销", "17-tray-card-after-click.png"),
        ], 9))
    pages.append(Image.open(EXP / "16-tray-card-annotated.png").convert("RGB"))

    # JPEG 编码后再封装 PDF，兼顾清晰度与体积
    jpeg_pages = []
    for p in pages:
        buf = BytesIO()
        p.save(buf, format="JPEG", quality=93, subsampling=0, optimize=True)
        buf.seek(0)
        jpeg_pages.append(Image.open(buf).convert("RGB"))
    jpeg_pages[0].save(OUT, "PDF", resolution=120.0, save_all=True, append_images=jpeg_pages[1:], quality=93)
    print(f"built {OUT} ({OUT.stat().st_size / 1024 / 1024:.2f} MB, {len(jpeg_pages)} pages)")


if __name__ == "__main__":
    main()
