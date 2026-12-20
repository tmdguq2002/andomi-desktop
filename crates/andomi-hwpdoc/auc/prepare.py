"""Offline maintenance only: python3 -B prepare.py ~/auc-ref/skill/auc-docs

Compile the original, trusted auc-docs prototypes into embedded ZIPs. No Python
or source checkout is needed at build time or on the user's machine.
"""
import json
import re
import sys
from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

source = Path(sys.argv[1])
sys.path.insert(0, str(source / "scripts"))
import hwpx_io as h
import gongmun
import report
import report_b
import yoji


def table_parts(parts, para, width):
    # Keep column-specific styles, the double rule under the header, and
    # subsequent body rows separately. The Rust writer computes cell sizes.
    start, rows = para.split('<hp:tr>', 1)
    rows, tail = rows.rsplit('</hp:tr>', 1)
    heights = []
    parts['width'] = str(width)
    for i, row in enumerate(rows.split('</hp:tr><hp:tr>')):
        heights.append(re.search(r'cellSz width="\d+" height="(\d+)"', row)[1])
        for j, (a, b) in enumerate(h.tc_spans(row)):
            tc = row[a:b]
            tc = re.sub(r'colAddr="\d+" rowAddr="\d+"', 'colAddr="{{col}}" rowAddr="{{row}}"', tc)
            parts[f'cell{i}{j}'] = re.sub(r'cellSz width="\d+"', 'cellSz width="{{width}}"', tc)
    parts['head_height'], parts['row_height'] = heights[:2]
    start = re.sub(r'rowCnt="\d+" colCnt="\d+"', 'rowCnt="{{rows}}" colCnt="{{cols}}"', start)
    parts['table'] = re.sub(r'height="\d+" heightRelTo', 'height="{{height}}" heightRelTo', start) + '{{cells}}' + tail


def prepare(kind):
    entries, xml = h.read_section(source / 'templates' / (kind + '.hwpx'))
    head, ps, tail = h.split_section(xml)
    parts = {}
    def line(name, index):
        parts[name] = h.clone_para(ps[index], [], '{{runs}}')

    common = dict(title='{{title}}', dept='{{dept}}', doc_no='{{dept}}-○○',
                  disclosure='{{disclosure}}', date='○○', purpose='{{intro}}',
                  summary='{{intro}}', subtitle='{{subtitle}}',
                  approvers=['{{a%d}}' % i for i in range(4)],
                  cooperators=['{{c%d}}' % i for i in range(6)])
    columns = ['{{value}}'] * 3
    rows = [columns, columns]
    if kind == 'yoji':
        prefix = yoji._header(ps[0], '{{date}}', '{{dept}}') + h.strip_linesegs(ps[1]) + ps[2]
        prefix += h.clone_para(ps[3], [('30', '{{title}}')]) + ps[4]
        prefix += h.strip_linesegs(ps[5]).replace('개  요', '{{label}}')
        for name, index in [('main', 6), ('dash', 10), ('dense', 20), ('dense_dash', 24)]:
            line(name, index)
        parts['photo'] = yoji._photo(ps[13], ['{{caption}}', '{{right}}'])
        table_parts(parts, h.build_table(ps[27], columns, rows, yoji.TABLE_WIDTH, '37', '38'), yoji.TABLE_WIDTH)
        section = head + prefix + '{{body}}' + tail
    elif kind == 'gongmun':
        first = ps[0].split('</hp:fieldBegin></hp:ctrl>')[0] + '</hp:fieldBegin></hp:ctrl><hp:t/></hp:run>{{runs}}</hp:p>'
        foot = ps[4]
        for key, val in [('수신', '{{to}}'), ('경유', '{{via}}'), ('결재제목', '{{title}}')]:
            first = h.set_cell(first, key, val)
        for key, val in [('발신명의', '{{sender}}'), ('각안수신처', '{{receivers}}'),
                         ('문서번호', common['doc_no']), ('시행일자', '○○'), ('공개여부', common['disclosure'])]:
            foot = h.set_cell(foot, key, val)
        for prefix, values in [('직위.', common['approvers']), ('협조직위.', common['cooperators'][:3])]:
            for i, val in enumerate(values, 1):
                foot = h.set_cell(foot, prefix + str(i), val)
        parts['first'] = h.strip_linesegs(first)
        line('main', 1)
        box = gongmun._box(ps[2], '{{heading}}', ['{{value}}'])
        row = next(para for para in re.findall(r'<hp:p\b[^>]*>(?:(?!<hp:p\b).)*?</hp:p>', box)
                   if '{{value}}' in para)
        parts['item'] = row
        parts['box'] = (box.replace(row, '{{items}}')
                        .replace('height="2057"', 'height="{{itemHeight}}"')
                        .replace('height="5021"', 'height="{{height}}"'))
        header, flat = gongmun._add_flat_body_style(entries['Contents/header.xml'].decode())
        entries['Contents/header.xml'] = header.encode()
        parts['flat'] = parts['first'].replace('paraPrIDRef="28"', f'paraPrIDRef="{flat}"', 1)
        parts['end'] = '<hp:run charPrIDRef="7">' + re.search(r'<hp:ctrl><hp:fieldEnd[^>]*/></hp:ctrl>', ps[3])[0] + '</hp:run>'
        section = head + '{{body}}' + h.strip_linesegs(foot) + tail
    else:
        mod = report if kind == 'report' else report_b
        # Ask the original generator for its filled cover and title box in memory.
        captured = {}
        def capture(path, data, section, more=None):
            captured.update({h.SECTION: section, **(more or {})})
        h.write_hwpx = capture
        build = report.build_report if mod is report else report_b.build_report_b
        build(dict(common, sections=[dict(title='제목', blocks=[dict(dash='항목')])]),
              source / 'templates' / (kind + '.hwpx'), None)
        if mod is report_b:
            entries[h.SECTION] = captured[h.SECTION].encode()
            head, ps, tail = h.split_section(entries[report_b.SECTION1].decode())
            generated = h.split_section(captured[report_b.SECTION1])[1]
            parts['photo'] = re.sub(r'<hp:ctrl><hp:fieldEnd[^>]*/></hp:ctrl>', '', h.strip_linesegs(ps[40]))
            parts['subtitle'] = generated[1]
            prefix = generated[0] + '{{subline}}' + ''.join(generated[2:4])
            indexes = [8, 15, 33, 23, 21, 16]
            heading, gap, table = 7, 6, 11
        else:
            generated = h.split_section(captured[h.SECTION])[1]
            prefix = ''.join(generated[:3])
            indexes = [4, 48, 43, 16]
            heading, gap, table = 3, 14, 7
            parts['photo'] = report._photo(ps[61], '{{caption}}')
        for name, index in zip(['main', 'dash', 'note', 'num', 'agenda', 'bullet'], indexes):
            line(name, index)
        parts['end'] = re.search(r'<hp:run charPrIDRef="\d+"><hp:ctrl><hp:fieldEnd[^>]+/></hp:ctrl>.*?</hp:run>', generated[-1])[0]
        parts['gap'] = ps[gap]
        for name, index in [('heading', heading), ('initial', 4 if mod is report_b else heading)]:
            prototype = mod._heading(ps[index], 0, '{{heading}}').replace('>Ⅰ<', '>{{roman}}<')
            widths = re.findall(r'<hp:(?:cellSz|sz) width="(\d+)"', prototype)
            parts['fixed'] = str(int(widths[0]) - int(widths[-1]))
            parts[name] = (prototype.replace('width="' + widths[0] + '"', 'width="{{total}}"')
                           .replace('width="' + widths[-1] + '"', 'width="{{width}}"'))
        table_parts(parts, mod._table(ps[table], columns, rows), mod.TABLE_WIDTH)
        section = head + prefix + '{{body}}' + tail

    for name in ('table', 'initial', 'heading', 'box'):
        if name in parts:
            parts[name] = re.sub(r'<hp:tbl id="\d+"', '<hp:tbl id="{{id}}"', parts[name])
    entries['Contents/section1.xml' if kind == 'report_b' else h.SECTION] = section.encode()
    entries['parts.json'] = json.dumps(parts, ensure_ascii=False).encode()
    with ZipFile(Path(__file__).with_name(kind + '.zip'), 'w') as out:
        for name, data in entries.items():
            if name.startswith('Preview/'):
                continue
            if name == 'Contents/content.hpf':
                data = re.sub(r'<opf:metadata>.*?</opf:metadata>', '<opf:metadata><opf:title/></opf:metadata>', data.decode(), flags=re.S).encode()
            out.writestr(ZipInfo(name), data, compress_type=ZIP_DEFLATED)


for layout in ['yoji', 'gongmun', 'report', 'report_b']:
    prepare(layout)
