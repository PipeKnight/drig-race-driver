# A race for two over the network

How two players race each other in DRIG. Both need the same version of DRIG and the same game files. Not on phones yet.

## Host

1. Open Race Day and set Discipline to *Host a Race for Two*. Choose car, livery, track and laps. Both players drive this car.
2. Press Continue. Race Options shows **Your Address**. Give it to the other player. They will see it, as with every direct connection: play with people you trust with it.
3. When their name appears, press Go To Race. The race starts once both have pressed it.

## Join

1. Open Race Day and set Discipline to *Join a Race for Two*.
2. Go to **Host's Address**, type the address and press Continue. The page then shows the host's car, track and laps. Choose a livery.
3. Press Continue and Go To Race.

## Which address works

- **The same home network:** the address that the page shows.
- **Over the internet, through the router:** the host's router must forward UDP port 45000 to the host's computer (look for "port forwarding" in its settings). The other player types the host's public address, not the one on the page. Remove the forwarding when you no longer need it.
- **Over the internet, with a virtual network (VPN) that both have joined:** the host's address in that network. The router needs no change.

### Opening the router's port

In the router's settings, forward **UDP port 45000** (UDP, not TCP) to the local address of the host's computer: the one Race Options shows as Your Address. The way is different in every router; its manual calls it "port forwarding", "virtual server" or "NAT". I have not been able to test this with a real router yet. If the other player still gets no answer:

- Is the host's page with Race Options open? The game listens only then.
- Did the computer get another local address since? Then forward the port to the new one, or give the computer a fixed address in the router.
- Is the address that the router itself shows for the internet the same as the one a "what is my IP" page shows? If not, the provider shares one address among several homes, and no forwarding helps. Ask the provider for a public address, let the other player host, or use a VPN that both join.
- Does the Windows firewall let DRIG through? See the next section.

## The question of the Windows firewall

When you host for the first time, Windows may ask whether DRIG may be reached over the network. Without a yes, the other player gets no answer. Allow private networks; public networks only if you want to host there. The game listens only while you host, from Race Options to the end of the race. The joining player needs no such permission.

## If it does not work

| The page says | Meaning |
|---|---|
| No answer yet | Wrong address, the host's page is closed, another player is already there, or a firewall or router is in between |
| The host has another version of DRIG | Install the same version on both computers |
| No race: the game files of the car or the route differ | One installation is changed, for example by a mod |
| Port 45000 of this computer is not free | Another copy of the game is hosting |
