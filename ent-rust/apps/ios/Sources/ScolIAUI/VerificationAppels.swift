#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran du module « Appels du jour » (une ligne dans `RegistreEcrans`).
let ecranVerificationAppels = EcranDeclare(.verificationAppels) { EcranVerificationAppels(modele: $0.modele) }

/// Appels du jour (socle 12), miroir de `VerificationAppels.kt` : séances sans appel complet, incohérences, relance du
/// professeur après confirmation. Le serveur juge le droit `appel.verifier`. Aucun cache hors ligne.
struct EcranVerificationAppels: View {
    let modele: AppModele
    @State private var rechargement = 0
    @State private var erreur: String?
    @State private var resultat: String?
    @State private var enCours = false
    @State private var aRelancer: (SeanceSansAppel, String)?

    private func relancer(_ s: SeanceSansAppel, _ jour: String) {
        enCours = true
        erreur = nil
        Task { @MainActor in
            defer { enCours = false; aRelancer = nil }
            do {
                _ = try await modele.client!.relancerAppel(s.creneauId, jour: jour)
                resultat = "Professeur relancé."
                rechargement += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : la relance n'est pas partie. Réessaie quand la connexion revient."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    var body: some View {
        List {
            if let r = resultat { Section { Text(r).font(Academie.police(.footnote)) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "verification-appels#\(rechargement)", charger: {
                direct(try await modele.client!.verificationAppelsJour())
            }) { v, _ in
                Section { Text(VerificationAppels.resume(v)).font(Academie.police(.footnote)) }
                Section("Séances sans appel complet") {
                    ForEach(VerificationAppels.ordonner(v.seancesSansAppel)) { s in
                        VStack(alignment: .leading, spacing: 6) {
                            Ligne(titre: VerificationAppels.titre(s), detail: VerificationAppels.detail(s))
                            Button("Relancer le professeur") { aRelancer = (s, v.jour) }
                                .buttonStyle(.bordered)
                                .disabled(enCours)
                        }
                    }
                }
                Section("Incohérences") {
                    if v.incoherences.isEmpty { Text("Aucune incohérence.") }
                    ForEach(v.incoherences) { i in
                        Ligne(titre: VerificationAppels.nomEleve(i), detail: VerificationAppels.libelleIncoherence(i.kind) + " · " + i.detail)
                    }
                }
            }
        }
        .navigationTitle("Appels du jour")
        .confirmationDialog("Relancer le professeur ?", isPresented: Binding(get: { aRelancer != nil }, set: { if !$0 { aRelancer = nil } }), titleVisibility: .visible) {
            if let (s, jour) = aRelancer {
                Button("Relancer") { relancer(s, jour) }
            }
            Button("Annuler", role: .cancel) { aRelancer = nil }
        } message: {
            if let (s, _) = aRelancer { Text("Un message part au professeur de \(VerificationAppels.titre(s)) pour qu'il fasse l'appel.") }
        }
        .masqueSiCapture()
    }
}
#endif
