use serde::{Serialize,Deserialize};
#[derive(Serialize,Deserialize)]
pub struct Enrollment{
    pub endpoint:String,
    pub certificate:Vec<u8>,
    pub pairing:String,
    #[serde(default)]
    pub credential:String,
}
#[derive(Serialize,Deserialize,Clone,Default)]
pub struct Sample{
 pub host:String,pub os:String,pub cpu:f64,pub ram:u64,pub ram_total:u64,
 pub disk:u64,pub disk_total:u64,pub net_in:u64,pub net_out:u64,pub uptime:u64
}
pub fn secret()->String{
 use ring::rand::{SecureRandom,SystemRandom};
 let mut b=[0u8;32];SystemRandom::new().fill(&mut b).expect("系统随机源不可用");
 hex::encode(b)
}
