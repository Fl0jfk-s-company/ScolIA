import ScolIACore
import SwiftUI
import WidgetKit

// Widget de l'écran d'accueil (socle 29, P16) : « 2 choses à faire », jamais un nom ni un titre de tâche. Il n'appelle pas le serveur :
// il répète le nombre lu par l'appli à sa dernière ouverture, effacé à la déconnexion.

struct EntreeAccueil: TimelineEntry {
    let date: Date
    let nombre: Int?
}

struct FournisseurAccueil: TimelineProvider {
    func placeholder(in context: Context) -> EntreeAccueil { EntreeAccueil(date: Date(), nombre: nil) }

    func getSnapshot(in context: Context, completion: @escaping (EntreeAccueil) -> Void) {
        completion(EntreeAccueil(date: Date(), nombre: context.isPreview ? 2 : Portail.lireWidget()))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<EntreeAccueil>) -> Void) {
        completion(Timeline(entries: [EntreeAccueil(date: Date(), nombre: Portail.lireWidget())], policy: .never))
    }
}

@main
struct WidgetAccueil: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "WidgetAccueil", provider: FournisseurAccueil()) { e in
            VStack(alignment: .leading) {
                Text("ScolIA").font(.caption).foregroundStyle(.secondary)
                Text(Portail.texteWidget(e.nombre)).font(.headline)
            }
            .containerBackground(.background, for: .widget)
        }
        .configurationDisplayName("À faire")
        .description("Le nombre de choses à faire, sans aucun nom.")
        .supportedFamilies([.systemSmall, .systemMedium])
    }
}
