#if os(iOS)
import ScolIACore
import SwiftUI

/// Absences à qualifier. Sans le droit, la lecture est refusée et la section ne s'affiche pas.
struct SectionQualification: View {
    let modele: AppModele
    @State private var version = 0
    @State private var liste: [EpisodeAQualifier] = []
    @State private var choisie: EpisodeAQualifier?
    @State private var erreur: String?

    var body: some View {
        Section(liste.isEmpty && erreur == nil ? "" : "Absences à qualifier") {
            if let e = erreur { MessageErreur(texte: e) }
            ForEach(liste) { e in
                VStack(alignment: .leading, spacing: 6) {
                    Ligne(titre: e.eleveLabel ?? "Élève",
                          detail: e.jourDebut == e.jourFin ? dateFr(e.jourDebut) : "\(dateFr(e.jourDebut)) au \(dateFr(e.jourFin))")
                    Button("Qualifier") { erreur = nil; choisie = e }.buttonStyle(.bordered)
                }
            }
        }
        .task(id: version) { liste = (try? await modele.client!.episodesAQualifier()) ?? [] }
        .confirmationDialog("Qualifier l'absence", isPresented: Binding(get: { choisie != nil }, set: { if !$0 { choisie = nil } }), titleVisibility: .visible) {
            if let e = choisie {
                ForEach(Qualifications.choix, id: \.code) { q in
                    Button(q.libelle) { qualifier(e, q.code) }
                }
            }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text(choisie?.eleveLabel ?? "")
        }
    }

    private func qualifier(_ e: EpisodeAQualifier, _ code: String) {
        Task { @MainActor in
            defer { version += 1 }
            do {
                try await modele.client!.qualifierEpisode(e.id, QualifierBody(qualification: code, version: e.version))
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
