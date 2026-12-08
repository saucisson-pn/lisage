# Machine register (M2-15, issue #27)

One section per machine that produced a deposit under
`bench-results/`. Only the human owner registers a machine; the
agent never edits this file. The hardware hash is the
8-hexadecimal-digit prefix of `hardware_hash` emitted by
`make machine-fingerprint`.

Template of one section:

    ## <short identifier>

    - Hardware hash: `<8 hexadecimal digits>`
    - CPU model: <model>
    - Physical cores: <count> (logical: <count>)
    - RAM total: <KiB>
    - Kernel: <release>

The section header names the identifier the run READMEs cite; the
`Hardware hash:` line is what the fingerprint matches (the example
line above is inert: `<8 hexadecimal digits>` is not a hexadecimal
string).
