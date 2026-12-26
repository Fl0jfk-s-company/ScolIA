#if os(iOS)
import ScolIACore
import SwiftUI

// Lecture seule : historique d'une ligne d'appel et incohérences d'un appel, miroir de `HistoriqueAppel.kt` (Android).
// Le serveur décide qui voit quoi ; un refus se dit en une phrase.

private func phrase(_ e: Error) -> String {
    if case ErreurApi.interdit = e { return "Vous n'avez pas accès à cette information." }
    return e.localizedDescription
}

/// « Historique » d'un élève sur la feuille d'appel : chaque changement d'état, par quel canal, pourquoi.
struct BoutonHistoriqueAppel: View {
    let modele: AppModele
    let appelId: String
    let eleveId: String
    let nom: String
    @State private var ouvert = false
    @State private var lignes: [LigneHistoriqueAppel]?
    @State private var erreur: String?

    var body: some View {
        Button("Historique") { ouvert = true }
            .buttonStyle(.borderless)
            .accessibilityIdentifier("historique-appel-\(eleveId)")
            .sheet(isPresented: $ouvert) {
                NavigationStack {
                    List {
                        if let e = erreur { MessageErreur(texte: e) }
                        if lignes == nil && erreur == nil { ProgressView() }
                        if let l = lignes, l.isEmpty { Text(HistoriqueAppel.aucun) }
                        ForEach(lignes ?? [], id: \.version) { l in
                            Ligne(titre: HistoriqueAppel.titre(l), detail: HistoriqueAppel.detail(l))
                        }
                    }
                    .navigationTitle("Historique : \(nom)")
                    .navigationBarTitleDisplayMode(.inline)
                    .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Fermer") { ouvert = false } } }
                    .task {
                        lignes = nil
                        erreur = nil
                        do { lignes = HistoriqueAppel.trier(try await modele.client!.historiqueLigneAppel(appelId, eleveId)) }
                        catch ErreurApi.nonAuthentifie { modele.sessionPerdue() }
                        catch { erreur = phrase(error) }
                    }
                }
            }
    }
}

/// « Incohérences » d'un appel : élèves dont les états se contredisent.
struct BoutonIncoherencesAppel: View {
    let modele: AppModele
    let appelId: String
    let noms: [String: String]
    @State private var ouvert = false
    @State private var lignes: [IncoherenceLigneAppel]?
    @State private var erreur: String?

    var body: some View {
        Button("Incohérences") { ouvert = true }
            .buttonStyle(.borderless)
            .accessibilityIdentifier("incoherences-appel")
            .sheet(isPresented: $ouvert) {
                NavigationStack {
                    List {
                        if let e = erreur { MessageErreur(texte: e) }
                        if lignes == nil && erreur == nil { ProgressView() }
                        if let l = lignes, l.isEmpty { Text(HistoriqueAppel.aucuneIncoherence) }
                        ForEach(lignes ?? []) { l in
                            Ligne(titre: noms[l.eleveId] ?? "Élève", detail: HistoriqueAppel.libelleIncoherence(l.code))
                        }
                    }
                    .navigationTitle("Incohérences de l'appel")
                    .navigationBarTitleDisplayMode(.inline)
                    .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Fermer") { ouvert = false } } }
                    .task {
                        lignes = nil
                        erreur = nil
                        do { lignes = try await modele.client!.incoherencesAppel(appelId) }
                        catch ErreurApi.nonAuthentifie { modele.sessionPerdue() }
                        catch { erreur = phrase(error) }
                    }
                }
            }
    }
}
#endif
