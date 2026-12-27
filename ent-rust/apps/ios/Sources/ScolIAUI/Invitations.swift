#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Invitations à un événement, miroir de `Invitations.kt` : suivre les réponses, publier ou clore la page.
struct EcranInvitations: View {
    let modele: AppModele

    var body: some View {
        Chargeur(modele: modele, cle: "invitations", charger: { direct(try await modele.client!.invitations()) }) { liste, _ in
            List {
                if liste.isEmpty { Text("Aucun événement. La création se fait sur le web.") }
                ForEach(liste) { e in
                    NavigationLink {
                        DetailSuiviInvitation(modele: modele, id: e.id)
                    } label: {
                        VStack(alignment: .leading) {
                            Text(e.reglages.titre).font(Academie.police(.headline))
                            Text("\(dateFr(e.reglages.debut)) · \(Invitations.statut(e.statut))")
                            Text(Invitations.bilan(e)).font(Academie.police(.footnote))
                        }
                    }
                }
            }
        }
        .navigationTitle("Invitations")
    }
}

private struct DetailSuiviInvitation: View {
    let modele: AppModele
    let id: String
    @State private var erreur: String?
    @State private var confirmer = false
    @State private var envoi = false

    var body: some View {
        Chargeur(modele: modele, cle: "invitation-\(id)", charger: { direct(try await modele.client!.invitation(id)) }) { d, recharger in
            let e = d.evenement
            let geste = Invitations.geste(e.statut)
            List {
                Section {
                    Text("\(dateFr(e.reglages.debut)) \(e.reglages.lieu ?? "")")
                    Text("\(Invitations.statut(e.statut)) · \(Invitations.bilan(e))")
                    if let erreur { MessageErreur(texte: erreur) }
                    Button(geste.1) { confirmer = true }.disabled(envoi)
                }
                Section("Réponses (\(d.reponses.count))") {
                    ForEach(d.reponses) { r in
                        Text("\(r.nom) \(r.prenom) \(r.classe ?? "") : \(r.presence ? "oui, \(r.personnes) personne(s)" : "non")")
                    }
                    Text("Sans réponse : \(d.invites.filter { $0.presence == nil }.count)")
                }
            }
            .navigationTitle(e.reglages.titre)
            .confirmationDialog(geste.1, isPresented: $confirmer, titleVisibility: .visible) {
                Button("Confirmer") { changer(geste.0, puis: recharger) }
                Button("Annuler", role: .cancel) {}
            }
        }
    }

    private func changer(_ statut: String, puis recharger: @escaping () -> Void) {
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                try await modele.client!.statutInvitation(id, statut)
                recharger()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
