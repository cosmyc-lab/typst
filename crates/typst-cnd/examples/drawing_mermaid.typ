#set document(title: "Drawings", author: "Jane Doe")
#import "@local/mmdr:0.0.1": mermaid

#figure(mermaid("erDiagram
  CUSTOMER ||--o{ ORDER : places"), caption: [Entities])

#figure(mermaid(```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> [*] : crash
```), caption: [States])

#figure(mermaid("sankey-beta
  A,B,10"), caption: [Unknown])

#mermaid("graph LR; Sun --> Plant")
