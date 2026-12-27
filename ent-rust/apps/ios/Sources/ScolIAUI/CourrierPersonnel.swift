#if os(iOS)
import ScolIACore
import SwiftUI

let ecranCourrier = EcranDeclare(.courrier) { EcranCourrier(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// « Mon courrier » (documents, socle 7, lot D12), miroir de `CourrierPersonnel.kt` : les courriers arrivés qui me sont
/// affectés, à marquer « traité » ou « classé » après confirmation ; en dessous, les courriers en retard de
/// l'établissement. Aucune donnée gardée hors ligne.
struct EcranCourrier: View {
    let modele: AppModele
    @State private var version = 0
    @State private var choix: (CourrierRecu, CourrierPersonnel.Suite)?
    @State private var envoi = false
    @State private var erreur: String?
    @State private var resultat: String?
    /// Les retards : un 403 veut dire « pas de droit de gestion » ; la section n'apparaît simplement pas.
    @State private var retards: [CourrierRecu]?

    var body: some View {
        List {
            if let r = resultat { Section { Text(r).accessibilityIdentifier("courrier-resultat") } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "courrier-\(version)", charger: { direct(try await modele.client!.monCourrier()) }) { liste, _ in
                Section("À traiter") {
                    if liste.isEmpty { Text("Aucun courrier à traiter.") }
                    ForEach(liste) { c in
                        VStack(alignment: .leading, spacing: 4) {
                            Text(CourrierPersonnel.titre(c))
                            let d = CourrierPersonnel.detail(c)
                            if !d.isEmpty { Text(d).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                            HStack {
                                ForEach(CourrierPersonnel.Suite.allCases, id: \.self) { s in
                                    Button(s.bouton) { erreur = nil; choix = (c, s) }
                                        .buttonStyle(.bordered)
                                        .disabled(envoi)
                                        .accessibilityIdentifier("courrier-\(s.rawValue)-\(c.id)")
                                }
                            }
                        }
                        .frame(minHeight: 44, alignment: .leading)
                        .accessibilityIdentifier("courrier-\(c.id)")
                    }
                }
            }
            if let l = retards {
                Section("En retard dans l'établissement") {
                    if l.isEmpty { Text("Aucun courrier en retard.") }
                    ForEach(l) { c in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(CourrierPersonnel.titre(c))
                            let d = CourrierPersonnel.detail(c)
                            if !d.isEmpty { Text(d).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                        }
                        .frame(minHeight: 44, alignment: .leading)
                        .accessibilityIdentifier("retard-\(c.id)")
                    }
                }
            }
        }
        .navigationTitle("Mon courrier")
        .masqueSiCapture()
        .task(id: version) { @MainActor in
            retards = try? await modele.client!.courriersEnRetard()
        }
        .confirmationDialog(choix.map { $0.1.bouton } ?? "", isPresented: Binding(get: { choix != nil }, set: { if !$0 { choix = nil } }), titleVisibility: .visible) {
            Button("Confirmer") { if let (c, s) = choix { Task { await changer(c, s) } } }
            Button("Annuler", role: .cancel) {}
        } message: {
            if let (c, s) = choix { Text(CourrierPersonnel.confirmation(c, s)) }
        }
    }

    @MainActor
    private func changer(_ c: CourrierRecu, _ s: CourrierPersonnel.Suite) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let r = try await modele.cles.executer(CourrierPersonnel.intention(c.id, s)) { (k: String) async throws -> CourrierRecu in
                try await modele.client!.changerSuiteCourrier(c.id, s, cle: k)
            }
            resultat = CourrierPersonnel.resultat(r)
            choix = nil
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = CourrierPersonnel.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
