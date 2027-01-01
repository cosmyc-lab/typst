#set document(title: "Tables", author: "Jane Doe")
#import "@local/tablex:0.0.1": tablex

// The author reads the cells once they have the marks of the adapter.
#tablex(columns: 1, map-drawn: cells => (cells.first() + (content: [#(int(cells.first().content.text) + 1)]),), [11])
