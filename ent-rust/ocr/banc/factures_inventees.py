"""Factures entièrement inventées (aucun tiers réel) pour comparer les lecteurs de scans.

À lancer depuis un dossier vide contenant un sous-dossier `bench/` ; écrit les images et `truth.json`.
Dépendances : reportlab, pypdfium2, pillow, numpy, et des polices DejaVu et Liberation.
"""
import random, json, io, os, datetime
from reportlab.pdfgen import canvas
from reportlab.lib.pagesizes import A4
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
import pypdfium2 as pdfium
from PIL import Image, ImageFilter, ImageEnhance
import numpy as np
for n,f in [("S","DejaVuSans"),("SB","DejaVuSans-Bold"),("L","LiberationSans-Regular"),("LS","LiberationSerif-Regular"),("LM","LiberationMono-Regular")]:
    import subprocess
    p=subprocess.check_output(["fc-match","-f","%{file}",f.replace("-Regular","").replace("-Bold",":bold")]).decode()
    pdfmetrics.registerFont(TTFont(n,p))
random.seed(48)
NOMS=["Papeterie des Trois Chênes","Énergie du Val Clair","Transports Belle-Rive","Restauration Les Olivettes","Entretien Soleil Levant","Informatique Pointe Nord","Librairie de l'Écluse","Menuiserie Dufresnoy"]
def luhn(base):
    for k in range(10):
        s=base+str(k); t=0
        for i,c in enumerate(reversed(s)):
            d=int(c)*(2 if i%2 else 1); t+=d-9 if d>9 else d
        if t%10==0: return s
def iban():
    bban="".join(random.choice("0123456789") for _ in range(23))
    chk=98-int(bban+"152700")%97
    return f"FR{chk:02d}{bban}"
def eur(c): 
    e,d=divmod(c,100); s=f"{e:,}".replace(",", " "); return f"{s},{d:02d} €"
truth=[]
for i in range(24):
    nom=random.choice(NOMS); font=random.choice(["S","L","LS","LM"]); layout=i%3
    date=datetime.date(2026,random.randint(1,11),random.randint(1,28)); ech=date+datetime.timedelta(days=30)
    ref=f"{random.choice(['FA','F','FAC'])}-2026-{random.randint(100,99999):05d}"
    cmd=f"CMD-2026-{random.randint(1,999):05d}"
    taux=random.choice([2000,1000,550])
    lignes=[(random.choice(["Ramettes de papier A4","Maintenance trimestrielle","Sortie en car","Repas préparés","Produits d'entretien","Licences logicielles","Manuels scolaires","Réparation de portes"]),random.randint(1,12),random.randint(500,40000)) for _ in range(random.randint(2,7))]
    ht=sum(q*pu for _,q,pu in lignes); tva=(ht*taux+5000)//10000; ttc=ht+tva
    siren=luhn("".join(random.choice("0123456789") for _ in range(8))); ib=iban()
    g=dict(reference=ref,date_facture=str(date),date_echeance=str(ech),total_ht=str(ht),total_tva=str(tva),total_ttc=str(ttc),siren=siren,iban=ib,numero_commande=cmd)
    truth.append(g)
    b=io.BytesIO(); c=canvas.Canvas(b,pagesize=A4); W,H=A4
    size=random.choice([9,10,11])
    def t(x,y,s,f=font,sz=size): c.setFont(f,sz); c.drawString(x,y,s)
    t(40,H-50,nom,"SB",16); t(40,H-68,f"{random.randint(1,90)} rue des Lilas, 76000 Rouen"); t(40,H-82,f"SIREN {siren[:3]} {siren[3:6]} {siren[6:]}")
    xr=350 if layout!=1 else 40; yr=H-120 if layout!=1 else H-110
    t(xr,yr,f"FACTURE N° {ref}" if layout!=2 else f"Facture n° {ref}","SB",12)
    d=lambda x:x.strftime("%d/%m/%Y")
    t(xr,yr-18,f"Date de facture : {d(date)}"); t(xr,yr-32,f"Date d'échéance : {d(ech)}"); t(xr,yr-46,f"Commande : {cmd}")
    y=H-220; t(40,y,"Désignation","SB"); t(330,y,"Qté","SB"); t(390,y,"PU HT","SB"); t(480,y,"Montant HT","SB")
    c.line(40,y-4,555,y-4); y-=20
    for lib,q,pu in lignes:
        t(40,y,lib); t(335,y,str(q)); t(390,y,eur(pu)); t(480,y,eur(q*pu)); y-=16
    y-=20
    x1,x2=(360,480) if layout!=2 else (40,200)
    for lab,v in [("Total HT",ht),(f"TVA {taux/100:g} %".replace(".",","),tva),("Total TTC",ttc)]:
        t(x1,y,lab,"SB" if "TTC" in lab else font); t(x2,y,eur(v)); y-=17
    y-=30; t(40,y,"Règlement par virement"); t(40,y-15,"IBAN : "+" ".join(ib[k:k+4] for k in range(0,len(ib),4)))
    t(40,60,"Pénalités de retard : trois fois le taux légal. Indemnité forfaitaire de recouvrement : 40 €.",sz=8)
    c.showPage(); c.save()
    page=pdfium.PdfDocument(b.getvalue())[0]
    img=page.render(scale=200/72).to_pil().convert("RGB")
    def noise(im,sd):
        a=np.asarray(im).astype(np.int16)+np.random.default_rng(i).normal(0,sd,(im.height,im.width,1)); return Image.fromarray(a.clip(0,255).astype(np.uint8))
    def jpg(im,q):
        o=io.BytesIO(); im.save(o,"JPEG",quality=q); return Image.open(io.BytesIO(o.getvalue())).convert("RGB")
    img.save(f"bench/{i:02d}_scan.png")
    # scan moyen : 150 dpi, un peu de travers, bruit
    s=img.resize((img.width*3//4,img.height*3//4),Image.LANCZOS).rotate(random.uniform(-1.5,1.5),expand=True,fillcolor="white",resample=Image.BICUBIC)
    jpg(noise(s,8),60).save(f"bench/{i:02d}_moyen.png")
    # photo de téléphone : de travers, ombre, flou, fond gris
    p=img.rotate(random.choice([-1,1])*random.uniform(2.5,6),expand=True,fillcolor=(120,115,105),resample=Image.BICUBIC)
    a=np.asarray(p).astype(np.float32); grad=np.linspace(1.0,0.55,a.shape[1])[None,:,None]
    p=Image.fromarray((a*grad).clip(0,255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.9))
    jpg(noise(p,7),55).save(f"bench/{i:02d}_photo.png")
    # fax / copie pâle à 100 dpi
    fx=ImageEnhance.Contrast(img.resize((img.width//2,img.height//2),Image.LANCZOS)).enhance(0.6)
    jpg(noise(fx,10),45).save(f"bench/{i:02d}_pale.png")
json.dump(truth,open("truth.json","w"))
