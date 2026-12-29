# Final notanib icon. Ribbon 5 of 824 narrower on each side than the equal-gap version (4 px at about 660 px).
# Writes notanib-logo.svg (icon shape), notanib-full.svg (square, no rounded corners or edge line) and one page per Mac size.
B,C='#8b1b30','#fcf8ef'
T='M236.8 0H587.2C760.1 0 824 63.9 824 236.8V587.2C824 760.1 760.1 824 587.2 824H236.8C63.9 824 0 760.1 0 587.2V236.8C0 63.9 63.9 0 236.8 0Z'
NIB='M412 236C424.8 315.9 540 391.1 540 503.9C540 583.8 499 621.4 493.9 706L330.1 706C325 621.4 284 583.8 284 503.9C284 391.1 399.2 315.9 412 236Z'
f=lambda v:f'{v:.2f}'.rstrip('0').rstrip('.')
def art(half=265,slit=12,hole=26,edge=12,full=False):
    c=735-half*59.6/(half-82); a,b=412-half,412+half; e=494.5 if hole else 518
    g=f'<path fill="{B}" d="M{f(a)} -4H{f(b)}V735L412 {f(c)}L{f(a)} 735Z"/><path fill="{C}" d="{NIB}"/>'
    if slit: g+=f'<path fill="{B}" d="M{f(412-slit/2)} 228H{f(412+slit/2)}V{e}H{f(412-slit/2)}Z"/>'
    if hole: g+=f'<circle fill="{B}" cx="412" cy="494.5" r="{hole}"/>'
    if full: return f'<path fill="{C}" d="M0 0H824V824H0Z"/>'+g
    return (f'<clipPath id="t"><path d="{T}"/></clipPath><path fill="{C}" d="{T}"/>'
      f'<path fill="none" stroke="#38261f" stroke-opacity=".16" stroke-width="{f(edge)}" clip-path="url(#t)" d="{T}"/><g clip-path="url(#t)">{g}</g>')
svg=lambda body,vb='0 0 824 824':f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}">{body}</svg>'
if __name__=='__main__':
    open('notanib-logo.svg','w').write(svg(art())); open('notanib-full.svg','w').write(svg(art(full=True)))
    # size: (artwork px, ribbon width px, slit px, hole). Edges land on whole pixels.
    S={16:(14,8,0,0),32:(26,16,2,0),64:(52,34,2,34),128:(104,66,2,28),256:(206,132,None,26),512:(412,266,None,26),1024:(824,530,None,26)}
    for n,(a,r,s,h) in S.items():
        u=824/a; m=(n-a)/2*u
        body=art(r/2*u,12 if s is None else s*u,h,max(12,2*u*.75))
        open(f's{n}.html','w').write(f'<style>body{{margin:0}}svg{{display:block;width:{n}px;height:{n}px}}</style>'+svg(body,f'{-m} {-m} {n*u} {n*u}'))
