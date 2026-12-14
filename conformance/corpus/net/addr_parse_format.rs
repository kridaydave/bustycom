// kind = "pass"
// stdout = "v4 \"127.0.0.1\" ok 127.0.0.1 127.0.0.1 octets=127.0.0.1\nv4 \"0.0.0.0\" ok 0.0.0.0 0.0.0.0 octets=0.0.0.0\nv4 \"255.255.255.255\" ok 255.255.255.255 255.255.255.255 octets=255.255.255.255\nv4 \"1.2.3.4\" ok 1.2.3.4 1.2.3.4 octets=1.2.3.4\nv4 \"256.1.1.1\" err invalid IPv4 address syntax AddrParseError(Ipv4)\nv4 \"1.2.3\" err invalid IPv4 address syntax AddrParseError(Ipv4)\nv4 \"1.2.3.4.5\" err invalid IPv4 address syntax AddrParseError(Ipv4)\nv4 \"1.2.3.04\" err invalid IPv4 address syntax AddrParseError(Ipv4)\nv4 \"01.2.3.4\" err invalid IPv4 address syntax AddrParseError(Ipv4)\nv4 \" 1.2.3.4\" err invalid IPv4 address syntax AddrParseError(Ipv4)\nv4 \"1.2.3.4 \" err invalid IPv4 address syntax AddrParseError(Ipv4)\nv4 \"\" err invalid IPv4 address syntax AddrParseError(Ipv4)\nv6 \"::1\" ok ::1 ::1 0 0 0 0 0 0 0 1\nv6 \"::\" ok :: :: 0 0 0 0 0 0 0 0\nv6 \"1::\" ok 1:: 1:: 1 0 0 0 0 0 0 0\nv6 \"fe80::1\" ok fe80::1 fe80::1 65152 0 0 0 0 0 0 1\nv6 \"2001:db8::1:0:0:1\" ok 2001:db8::1:0:0:1 2001:db8::1:0:0:1 8193 3512 0 0 1 0 0 1\nv6 \"::ffff:192.0.2.128\" ok ::ffff:192.0.2.128 ::ffff:192.0.2.128 0 0 0 0 0 65535 49152 640\nv6 \"1:2:3:4:5:6:7:8\" ok 1:2:3:4:5:6:7:8 1:2:3:4:5:6:7:8 1 2 3 4 5 6 7 8\nv6 \"1:2:3:4:5:6:7:8:9\" err invalid IPv6 address syntax AddrParseError(Ipv6)\nv6 \"1:2:3:4:5:6:7::\" ok 1:2:3:4:5:6:7:0 1:2:3:4:5:6:7:0 1 2 3 4 5 6 7 0\nv6 \"1:2:3:4:5:6:7::8\" err invalid IPv6 address syntax AddrParseError(Ipv6)\nv6 \"::1:2:3:4:5:6:7:8\" err invalid IPv6 address syntax AddrParseError(Ipv6)\nv6 \"1::2::3\" err invalid IPv6 address syntax AddrParseError(Ipv6)\nv6 \"1:::2\" err invalid IPv6 address syntax AddrParseError(Ipv6)\nv6 \"0001:0002::\" ok 1:2:: 1:2:: 1 2 0 0 0 0 0 0\nv6 \"::1.2.3.4\" ok ::102:304 ::102:304 0 0 0 0 0 0 258 772\nv6 \"1:2:3:4:5:6:1.2.3.4\" ok 1:2:3:4:5:6:102:304 1:2:3:4:5:6:102:304 1 2 3 4 5 6 258 772\nv6 \"::ffff:1.2.3.4.5\" err invalid IPv6 address syntax AddrParseError(Ipv6)\nv6 \"::1%1\" err invalid IPv6 address syntax AddrParseError(Ipv6)\nv6 \"[::1]\" err invalid IPv6 address syntax AddrParseError(Ipv6)\nv6 \"0:0:0:0:0:0:0:0\" ok :: :: 0 0 0 0 0 0 0 0\nsa \"1.2.3.4:80\" ok 1.2.3.4:80 1.2.3.4:80\nsa \"[::1]:80\" ok [::1]:80 [::1]:80\nsa \"::1:80\" err invalid socket address syntax AddrParseError(Socket)\nsa \"[::1%1]:80\" ok [::1%1]:80 [::1%1]:80\nsa \"[fe80::1%2]:8080\" ok [fe80::1%2]:8080 [fe80::1%2]:8080\nsa \"[::1%25eth0]:80\" err invalid socket address syntax AddrParseError(Socket)\nsa \"1.2.3.4\" err invalid socket address syntax AddrParseError(Socket)\nsa \"[::]:0\" ok [::]:0 [::]:0\nsa \"1.2.3.4:65535\" ok 1.2.3.4:65535 1.2.3.4:65535\nsa \"1.2.3.4:65536\" err invalid socket address syntax AddrParseError(Socket)\nsa \"zzz\" err invalid socket address syntax AddrParseError(Socket)\nip \"1.2.3.4\" ok 1.2.3.4 v4=true v6=false\nip \"::1\" ok ::1 v4=false v6=true\nip \"256.1.1.1\" err invalid IP address syntax AddrParseError(Ip)\nip \"::ffff:1.2.3.4:5\" err invalid IP address syntax AddrParseError(Ip)\nsv4 \"1.2.3.4:80\" ok 1.2.3.4:80 ip=1.2.3.4 port=80\nsv4 \"1.2.3.4:080\" ok 1.2.3.4:80 ip=1.2.3.4 port=80\nsv4 \"1.2.3.4:\" err invalid IPv4 socket address syntax AddrParseError(SocketV4)\nsv4 \":80\" err invalid IPv4 socket address syntax AddrParseError(SocketV4)\nsv4 \"1.2.3.4\" err invalid IPv4 socket address syntax AddrParseError(SocketV4)\nsv4 \"1.2.3.4: 80\" err invalid IPv4 socket address syntax AddrParseError(SocketV4)\nsv6 \"[::1]:80\" ok [::1]:80 flow=0 scope=0\nsv6 \"::1:80\" err invalid IPv6 socket address syntax AddrParseError(SocketV6)\nsv6 \"[::1%3]:443\" ok [::1%3]:443 flow=0 scope=3\nsv6 \"[::1%eth0]:80\" err invalid IPv6 socket address syntax AddrParseError(SocketV6)\nsv6 \"[::1]:80x\" err invalid IPv6 socket address syntax AddrParseError(SocketV6)\nsv6 \"[::]:0\" ok [::]:0 flow=0 scope=0\nnew 1.2.3.4:5678 1.2.3.4:5678 ip=1.2.3.4 port=5678\nnew6 [fe80::1%9]:443 [fe80::1%9]:443 flow=7 scope=9\nscope0 [::1]:80 [::1]:80\nconsts 0.0.0.0 127.0.0.1 255.255.255.255 :: ::1\npreds true true true true true\nfrom bytes ::ffff:192.0.2.128 0 128 192\nmapped 192.0.2.128\nfrom4 192.0.2.1 9.8.7.6\nfrom6 1:2:3:4:5:6:7:8\neq true true clone 1.2.3.4:80\ncopy ::1 true\noctets 10 0 0 1\nrebuilt 10.11.12.13:9 [::ffff:192.0.2.128]:80 ::ffff:192.0.2.128\n"
// exit = 0
//
// `std::net`: the address types with their parsers and their printing, compared
// against rustc on the same table. serde_core's `Serialize`/`Deserialize` impls for
// this family were refused at `lib.rs:106` because `std::net` shipped as a module
// with no items in it; this is the surface those impls reach.
//
// Every row is a construct a crate writes: `parse::<T>()` for each of the six
// types, the six families of `AddrParseError` through both `Display` and `Debug`
// (serde's `FromStrVisitor` needs `T::Err: Display`), the octets and segments the
// non-human-readable arms read, `new`/`ip`/`port`/`flowinfo`/`scope_id`, the two
// `From<[u8; N]>` conversions the binary arms call, and `Copy`/`Clone`/`Eq`/`Debug`.
//
// The table is where an invented answer would show. A leading zero in an IPv4
// field is refused (`1.2.3.04`), so is a field over 255 and a fifth field; `::`
// may elide one run and no more (`1::2::3` is refused, `1:2:3:4:5:6:7::` is not, and
// `1:2:3:4:5:6:7::8` is refused because the elision would be empty); an embedded
// IPv4 tail fills the last two groups (`::1.2.3.4` is `::102:304`, and prints in
// hex because it is not IPv4-mapped); printing compresses the longest run of two
// or more zero groups and `::ffff:a.b.c.d` prints dotted; a scope id is decimal and
// only inside brackets (`[::1%1]:80` parses, `[::1%eth0]:80` does not, and a bare
// `::1%1` is not an `Ipv6Addr`); a port keeps leading zeros (`:080` is port 80) and
// saturates at 65535.
//
// `parse` reaches the type's own `FromStr` impl when the type is named at the call.
// Leaving the turbofish off a `parse` whose answer is unwrapped into a typed binding
// does not reach it: this build threads no place's expectation through `unwrap`, so
// the answer falls back to an integer and the binding refuses. That is a wall in
// `str::parse`'s inference, not in this surface, and it is named rather than papered
// over.
// ---
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};

fn main() {
    let v4 = [
        "127.0.0.1", "0.0.0.0", "255.255.255.255", "1.2.3.4",
        "256.1.1.1", "1.2.3", "1.2.3.4.5", "1.2.3.04", "01.2.3.4", " 1.2.3.4", "1.2.3.4 ", "",
    ];
    let mut i = 0;
    while i < v4.len() {
        let text = v4[i];
        match text.parse::<Ipv4Addr>() {
            Ok(addr) => {
                let o = addr.octets();
                println!("v4 {:?} ok {} {:?} octets={}.{}.{}.{}", text, addr, addr, o[0], o[1], o[2], o[3])
            }
            Err(err) => println!("v4 {:?} err {} {:?}", text, err, err),
        }
        i = i + 1;
    }
    let v6 = [
        "::1", "::", "1::", "fe80::1", "2001:db8::1:0:0:1", "::ffff:192.0.2.128",
        "1:2:3:4:5:6:7:8", "1:2:3:4:5:6:7:8:9", "1:2:3:4:5:6:7::", "1:2:3:4:5:6:7::8",
        "::1:2:3:4:5:6:7:8", "1::2::3", "1:::2", "0001:0002::", "::1.2.3.4",
        "1:2:3:4:5:6:1.2.3.4", "::ffff:1.2.3.4.5", "::1%1", "[::1]", "0:0:0:0:0:0:0:0",
    ];
    let mut i = 0;
    while i < v6.len() {
        let text = v6[i];
        match text.parse::<Ipv6Addr>() {
            Ok(addr) => {
                let g = addr.segments();
                println!("v6 {:?} ok {} {:?} {} {} {} {} {} {} {} {}", text, addr, addr, g[0], g[1], g[2], g[3], g[4], g[5], g[6], g[7])
            }
            Err(err) => println!("v6 {:?} err {} {:?}", text, err, err),
        }
        i = i + 1;
    }
    let sockets = [
        "1.2.3.4:80", "[::1]:80", "::1:80", "[::1%1]:80", "[fe80::1%2]:8080",
        "[::1%25eth0]:80", "1.2.3.4", "[::]:0", "1.2.3.4:65535", "1.2.3.4:65536", "zzz",
    ];
    let mut i = 0;
    while i < sockets.len() {
        let text = sockets[i];
        match text.parse::<SocketAddr>() {
            Ok(addr) => println!("sa {:?} ok {} {:?}", text, addr, addr),
            Err(err) => println!("sa {:?} err {} {:?}", text, err, err),
        }
        i = i + 1;
    }
    let ips = ["1.2.3.4", "::1", "256.1.1.1", "::ffff:1.2.3.4:5"];
    let mut i = 0;
    while i < ips.len() {
        let text = ips[i];
        match text.parse::<IpAddr>() {
            Ok(addr) => println!("ip {:?} ok {} v4={} v6={}", text, addr, addr.is_ipv4(), addr.is_ipv6()),
            Err(err) => println!("ip {:?} err {} {:?}", text, err, err),
        }
        i = i + 1;
    }
    let sv4s = ["1.2.3.4:80", "1.2.3.4:080", "1.2.3.4:", ":80", "1.2.3.4", "1.2.3.4: 80"];
    let mut i = 0;
    while i < sv4s.len() {
        let text = sv4s[i];
        match text.parse::<SocketAddrV4>() {
            Ok(addr) => println!("sv4 {:?} ok {} ip={} port={}", text, addr, addr.ip(), addr.port()),
            Err(err) => println!("sv4 {:?} err {} {:?}", text, err, err),
        }
        i = i + 1;
    }
    let sv6s = ["[::1]:80", "::1:80", "[::1%3]:443", "[::1%eth0]:80", "[::1]:80x", "[::]:0"];
    let mut i = 0;
    while i < sv6s.len() {
        let text = sv6s[i];
        match text.parse::<SocketAddrV6>() {
            Ok(addr) => println!("sv6 {:?} ok {} flow={} scope={}", text, addr, addr.flowinfo(), addr.scope_id()),
            Err(err) => println!("sv6 {:?} err {} {:?}", text, err, err),
        }
        i = i + 1;
    }

    let mut built = SocketAddrV4::new(Ipv4Addr::new(1, 2, 3, 4), 5678);
    println!("new {} {:?} ip={} port={}", built, built, built.ip(), built.port());
    let mut six = SocketAddrV6::new(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1), 443, 7, 9);
    println!("new6 {} {:?} flow={} scope={}", six, six, six.flowinfo(), six.scope_id());
    let zero_scope = SocketAddrV6::new(Ipv6Addr::LOCALHOST, 80, 0, 0);
    println!("scope0 {} {:?}", zero_scope, zero_scope);
    println!("consts {} {} {} {} {}", Ipv4Addr::UNSPECIFIED, Ipv4Addr::LOCALHOST, Ipv4Addr::BROADCAST, Ipv6Addr::UNSPECIFIED, Ipv6Addr::LOCALHOST);
    println!("preds {} {} {} {} {}", Ipv4Addr::UNSPECIFIED.is_unspecified(), Ipv4Addr::BROADCAST.is_broadcast(), Ipv4Addr::LOCALHOST.is_loopback(), Ipv6Addr::LOCALHOST.is_loopback(), Ipv6Addr::UNSPECIFIED.is_unspecified());
    let mut mapped = Ipv6Addr::from([0u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 192, 0, 2, 128]);
    let raw = mapped.octets();
    println!("from bytes {} {} {} {}", mapped, raw[0], raw[15], mapped.octets()[12]);
    match mapped.to_ipv4_mapped() {
        Some(inner) => println!("mapped {}", inner),
        None => println!("mapped none"),
    }
    println!("from4 {} {}", Ipv4Addr::from([192, 0, 2, 1]), IpAddr::from(Ipv4Addr::new(9, 8, 7, 6)));
    println!("from6 {}", IpAddr::from(Ipv6Addr::new(1, 2, 3, 4, 5, 6, 7, 8)));
    let first: SocketAddr = "1.2.3.4:80".parse::<SocketAddr>().unwrap_or("0.0.0.0:0".parse::<SocketAddr>().unwrap());
    let second: SocketAddr = "1.2.3.4:80".parse::<SocketAddr>().unwrap();
    println!("eq {} {} clone {}", first == second, first != "1.2.3.4:81".parse::<SocketAddr>().unwrap(), second.clone());
    let copy_of = Ipv6Addr::from([0u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    let copies = copy_of;
    println!("copy {} {}", copy_of, copies == Ipv6Addr::LOCALHOST);
    let families = Ipv4Addr::new(10, 0, 0, 1).octets();
    println!("octets {} {} {} {}", families[0], families[1], families[2], families[3]);
    built = SocketAddrV4::new(Ipv4Addr::new(10, 11, 12, 13), 9);
    six = SocketAddrV6::new(Ipv6Addr::new(0, 0, 0, 0, 0, 0xffff, 0xc000, 0x0280), 80, 0, 0);
    println!("rebuilt {} {} {}", built, six, mapped);
}
