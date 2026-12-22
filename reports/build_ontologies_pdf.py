"""Build docs/ontologies-and-lattice.pdf from the editable Markdown guide.

Requires Python and ReportLab. From the repository root:
    python -m pip install reportlab
    python reports/build_ontologies_pdf.py
"""

from pathlib import Path
import re
from xml.sax.saxutils import escape

from reportlab.lib import colors
from reportlab.lib.enums import TA_CENTER
from reportlab.lib.pagesizes import letter
from reportlab.lib.styles import getSampleStyleSheet, ParagraphStyle
from reportlab.lib.units import inch
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.platypus import SimpleDocTemplate, Paragraph, Spacer, PageBreak, Table, TableStyle, Flowable

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / 'reports' / 'ontologies-and-lattice.md'
OUTPUT = ROOT / 'reports' / 'ontologies-and-lattice.pdf'

FONT_DIR = Path(r'C:\Windows\Fonts')
pdfmetrics.registerFont(TTFont('DejaVu', str(FONT_DIR / 'arial.ttf')))
pdfmetrics.registerFont(TTFont('DejaVu-Bold', str(FONT_DIR / 'arialbd.ttf')))
pdfmetrics.registerFont(TTFont('DejaVu-Italic', str(FONT_DIR / 'ariali.ttf')))

class ShopDiagram(Flowable):
    def __init__(self):
        super().__init__(); self.width=450; self.height=85
    def draw(self):
        c=self.canv
        nodes=[(5,18,120,48,'Customer','name, email'),(165,18,120,48,'Order','placed_at, status'),(325,18,120,48,'Product','sku, price')]
        for x,y,w,h,title,sub in nodes:
            c.setFillColor(colors.HexColor('#EEF4FA')); c.setStrokeColor(colors.HexColor('#41627F')); c.roundRect(x,y,w,h,7,fill=1,stroke=1)
            c.setFillColor(colors.HexColor('#17324D')); c.setFont('DejaVu-Bold',11); c.drawCentredString(x+w/2,y+29,title)
            c.setFont('DejaVu',8); c.drawCentredString(x+w/2,y+14,sub)
        c.setStrokeColor(colors.HexColor('#B45B35')); c.setLineWidth(1.4)
        c.line(165,42,125,42); c.line(285,42,325,42)
        c.setFillColor(colors.HexColor('#543')); c.setFont('DejaVu',8)
        c.drawCentredString(145,53,'customer'); c.drawCentredString(305,53,'items (many)')

styles=getSampleStyleSheet()
styles.add(ParagraphStyle(name='Cover',parent=styles['Title'],fontName='DejaVu-Bold',fontSize=25,leading=31,textColor=colors.HexColor('#17324D'),alignment=TA_CENTER,spaceAfter=20))
styles.add(ParagraphStyle(name='H1x',parent=styles['Heading1'],fontName='DejaVu-Bold',fontSize=17,leading=21,textColor=colors.HexColor('#17324D'),spaceAfter=9,keepWithNext=True))
styles.add(ParagraphStyle(name='H2x',parent=styles['Heading2'],fontName='DejaVu-Bold',fontSize=11,leading=14,textColor=colors.HexColor('#B45B35'),spaceBefore=6,spaceAfter=4,keepWithNext=True))
styles.add(ParagraphStyle(name='Bodyx',parent=styles['BodyText'],fontName='DejaVu',fontSize=9,leading=12,spaceAfter=5,textColor=colors.HexColor('#263746')))
styles.add(ParagraphStyle(name='Cellx',parent=styles['BodyText'],fontName='DejaVu',fontSize=7.5,leading=9.5,textColor=colors.HexColor('#263746')))
styles.add(ParagraphStyle(name='CellHeadx',parent=styles['BodyText'],fontName='DejaVu-Bold',fontSize=7.5,leading=9.5,textColor=colors.white))

def inline(s):
    s=escape(s.strip()).replace('—','–').replace('→','to').replace('←','from')
    s=re.sub(r'\*\*(.+?)\*\*',r'<b>\1</b>',s)
    s=re.sub(r'\*(.+?)\*',r'<i>\1</i>',s)
    s=re.sub(r'`(.+?)`',r'<font name="DejaVu-Bold">\1</font>',s)
    return s

def footer(canvas,doc):
    canvas.saveState(); w,h=letter
    canvas.setStrokeColor(colors.HexColor('#D5DEE7')); canvas.line(.7*inch,.55*inch,w-.7*inch,.55*inch)
    canvas.setFont('DejaVu',8); canvas.setFillColor(colors.HexColor('#647484'))
    canvas.drawString(.72*inch,.37*inch,'Lattice | Ontologies in plain language'); canvas.drawRightString(w-.72*inch,.37*inch,str(doc.page)); canvas.restoreState()

def render_table(rows):
    parsed=[[Paragraph(inline(x),styles['CellHeadx'] if i==0 else styles['Cellx']) for x in row] for i,row in enumerate(rows)]
    widths=[None]*(max(map(len,rows)))
    t=Table(parsed,colWidths=[(7.0*inch)/len(widths)]*len(widths),repeatRows=1,hAlign='LEFT')
    t.setStyle(TableStyle([('BACKGROUND',(0,0),(-1,0),colors.HexColor('#315875')),('ROWBACKGROUNDS',(0,1),(-1,-1),[colors.white,colors.HexColor('#F2F6F9')]),('GRID',(0,0),(-1,-1),.35,colors.HexColor('#B7C5D0')),('VALIGN',(0,0),(-1,-1),'TOP'),('LEFTPADDING',(0,0),(-1,-1),5),('RIGHTPADDING',(0,0),(-1,-1),5),('TOPPADDING',(0,0),(-1,-1),4),('BOTTOMPADDING',(0,0),(-1,-1),4)]))
    return t

lines=SOURCE.read_text(encoding='utf-8-sig').splitlines(); story=[]; i=0
while i<len(lines):
    raw=lines[i].strip()
    if not raw: i+=1; continue
    if raw.startswith('|'):
        rows=[]
        while i<len(lines) and lines[i].strip().startswith('|'):
            row=[x.strip() for x in lines[i].strip().strip('|').split('|')]
            if not all(re.fullmatch(r':?-{3,}:?',x) for x in row): rows.append(row)
            i+=1
        if rows: story.append(render_table(rows)); story.append(Spacer(1,6))
        continue
    if raw.startswith('# '):
        story += [Spacer(1,1.05*inch),Paragraph(inline(raw[2:]),styles['Cover']),Paragraph('A beginner-friendly guide for developers, domain experts, and technical evaluators',styles['Bodyx']),Spacer(1,.35*inch),ShopDiagram(),PageBreak()]
    elif raw.startswith('## '):
        if re.match(r'## (4|5|7|9|11|12|13|14)\.', raw):
            story.append(PageBreak())
        story.append(Paragraph(inline(raw[3:]),styles['H1x']))
    elif raw.startswith('### '): story.append(Paragraph(inline(raw[4:]),styles['H2x']))
    elif raw.startswith('- '): story.append(Paragraph('&bull; '+inline(raw[2:]),styles['Bodyx']))
    elif raw.startswith('> '): story.append(Paragraph('<i>'+inline(raw[2:])+'</i>',styles['Bodyx']))
    else: story.append(Paragraph(inline(raw),styles['Bodyx']))
    i+=1

doc=SimpleDocTemplate(str(OUTPUT),pagesize=letter,rightMargin=.78*inch,leftMargin=.78*inch,topMargin=.65*inch,bottomMargin=.75*inch,title='Ontologies, in plain language - and what Lattice does',author='Lattice project',subject='Beginner guide to ontologies and the Lattice project')
doc.build(story,onFirstPage=footer,onLaterPages=footer)
print(OUTPUT)
