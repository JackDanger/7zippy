import random,sys,os
# usage: gen.py out size_bytes [seed]  (word-salad text)
out,size=sys.argv[1],int(sys.argv[2]); seed=int(sys.argv[3]) if len(sys.argv)>3 else 1
r=random.Random(seed); vocab=[''.join(r.choice('abcdefghijklmnopqrstuvwxyz') for _ in range(r.randint(3,9))) for _ in range(5000)]
with open(out,'wb') as f:
    n=0
    while n<size:
        s=(' '.join(r.choice(vocab) for _ in range(2000))+'\n').encode(); f.write(s); n+=len(s)
