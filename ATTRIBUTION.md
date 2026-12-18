# Credits and source provenance

This repository currently contains planning documents. The experimental Zig build lives in a separate checkout. The following credits describe the work behind our research. No third-party implementation, model or binary is bundled here.

## Foundations

- **[Aetherall and the tobiifree contributors](https://github.com/Aetherall/tobiifree)** developed the USB protocol implementation, driver and Linux daemon on which the prototype depends. [GPL version 3](https://github.com/Aetherall/tobiifree/blob/main/LICENSE).
- **[Ridoc and the TobiiArgus contributors](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux/tree/deeb856d542e4c4d31bbf066462c514a71d89d0c)** built the OpenTrack bridge, head movement estimation and calibration interface we evaluated. Our local prototype adapts that revision for head-only steering, tracking recovery and guided centering. [GPL version 3](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux/blob/deeb856d542e4c4d31bbf066462c514a71d89d0c/LICENSE).

## Other references

- [OpenTrack contributors](https://github.com/opentrack/opentrack) provided the separate application used to test the prototype’s UDP output. Review [module licences](https://github.com/opentrack/opentrack/blob/master/OPENTRACK-LICENSING.txt), file headers and third-party notices individually before reuse.
- [njmill and the tobii-linux contributors](https://github.com/njmill/tobii-linux) documented a possible route to infrared frames and facial tracking. [Apache License 2.0](https://github.com/njmill/tobii-linux/blob/main/LICENSE). External models have their own terms.
- [Lawstorant and the Boxflat contributors](https://github.com/Lawstorant/boxflat) inspired the device-oriented desktop experience. [GPL version 3](https://github.com/Lawstorant/boxflat/blob/main/LICENSE).
- Tobii’s [head tracking documentation](https://help.tobii.com/hc/en-us/articles/360019437578-Technology-behind-head-tracking) and SCS Software’s [input documentation](https://modding.scssoft.com/wiki/Documentation/Engine/Advanced_input_configuration) inform our compatibility goals. This is an independent community project.

## When importing or porting material

For each reused component, record the upstream URL, exact revision, source and destination paths, original copyright and permission notices, applicable licence, dated changes and location of the bundled licence text. Include attribution required by any upstream NOTICE file. Record dependencies, models and assets separately. Verify terms at the revision used before merging.

Treat a direct Rust translation as derived work. Keep the upstream notices in the relevant files and mark modifications. General acknowledgements here cannot replace required notices. If the Zig prototype is distributed separately, provide its actual modified source and corresponding build instructions with that distribution.

Before a release, verify credits in the application and packaged licences, and make the complete corresponding source and build scripts for the shipped version available alongside the download.
