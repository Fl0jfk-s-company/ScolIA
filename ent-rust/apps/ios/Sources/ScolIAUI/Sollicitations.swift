#if os(iOS)
import ScolIACore
import SwiftUI

/// Remplacements qu'on me propose (ou impose) : accepter, refuser avec un motif codé, accuser réception.
struct SectionSollicitations: View {
    let modele: AppModele
    @State private var version = 0
    @State private var liste: [Sollicitation] = []
    @State private var aRefuser: Sollicitation?
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        let ouvertes = Sollicitations.aTraiter(liste)
        Section(ouvertes.isEmpty && erreur == nil ? "" : "Remplacements à traiter") {
            if let e = erreur { MessageErreur(texte: e) }
            ForEach(ouvertes) { s in
                VStack(alignment: .leading, spacing: 6) {
                    if let c = s.seance {
                        Text("\(dateFr(c.jour)) \(String(c.heureDebut.prefix(5)))-\(String(c.heureFin.prefix(5))) · \(c.classe) · \(c.matiereLibelle)").font(.headline)
                    }
                    Text(s.message)
                    if s.etat == "designee" {
                        Button("J'ai bien reçu") { agir { try await modele.client!.accuserSollicitation(s.id) } }
                    } else {
                        Button("Accepter") { agir { try await modele.client!.accepterSollicitation(s.id) } }
                        Button("Refuser", role: .destructive) { aRefuser = s }
                    }
                }
                .buttonStyle(.borderless)
                .disabled(envoi)
            }
        }
        // Lecture de confort : son échec ne gêne pas la déclaration d'absence.
        .task(id: version) { liste = (try? await modele.client!.mesSollicitations()) ?? [] }
        .confirmationDialog("Pourquoi refuser ?", isPresented: Binding(get: { aRefuser != nil }, set: { if !$0 { aRefuser = nil } }), titleVisibility: .visible) {
            if let s = aRefuser {
                ForEach(Sollicitations.motifs, id: \.code) { m in
                    Button(m.libelle) { agir { try await modele.client!.refuserSollicitation(s.id, motif: m.code) } }
                }
            }
            Button("Annuler", role: .cancel) {}
        }
    }

    private func agir(_ action: @escaping () async throws -> Void) {
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false; version += 1 }
            do {
                try await action()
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
