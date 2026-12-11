//! Experimental bounded admission planner. Not wired to texture loading yet.
//! A caller must prove resource identity and lifetime before submitting work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate { pub key: [u8;32], pub bytes: u64, pub predicted_uses: u32 }
pub fn plan(candidates:&[Candidate], capacity:u64, slots:usize)->Vec<Candidate> {
    let mut sorted:Vec<_>=candidates.iter().copied().filter(|c|c.bytes>0 && c.predicted_uses>0 && c.bytes<=capacity).collect();
    sorted.sort_unstable_by(|a,b| ((b.predicted_uses as u128)*a.bytes as u128).cmp(&((a.predicted_uses as u128)*b.bytes as u128)).then(a.key.cmp(&b.key)));
    let mut selected:Vec<Candidate>=Vec::new(); let mut left=capacity;
    for c in sorted { if selected.len()>=slots {break;} if c.bytes<=left && !selected.iter().any(|s|s.key==c.key) {left-=c.bytes;selected.push(c);} }
    selected
}
#[cfg(test)] mod tests {use super::*; #[test] fn bounded_deduplicated(){let a=Candidate{key:[1;32],bytes:4,predicted_uses:8};let b=Candidate{key:[2;32],bytes:8,predicted_uses:1};assert_eq!(plan(&[b,a,a],8,2),vec![a]);assert!(plan(&[a],0,3).is_empty());}}
