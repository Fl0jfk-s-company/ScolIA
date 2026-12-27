#if os(iOS)
import ScolIACore
import SwiftUI

// Ce que j'ai reçu (socle 8, N8 et N14), miroir de `AvisRecus.kt` : mes avis remis, leur état, les canaux utilisés. Jamais le contenu
// d'un message (il se lit dans l'ENT). Un avis qui demande une preuve (urgence 2 ou 3) se confirme par « J'ai pris connaissance »,
// geste jamais déduit d'une ouverture. « Tout marquer comme lu » ne change que l'affichage. Rien en cache hors ligne.

struct SectionAvisRecus: View {
    let modele: AppModele
    @State private var erreur: String?
    @State private var envoi = false
    @State private var pourquoi: [String: PourquoiAvis] = [:]

    var body: some View {
        Chargeur(modele: modele, cle: "avis-recus", charger: {
            Lecture(valeur: AvisRecus.trier(try await modele.client!.mesAvisRecus()), horsLigne: false, horodatage: Date())
        }) { avis, recharger in
            Section("Ce que j'ai reçu") {
                if let e = erreur { MessageErreur(texte: e) }
                if avis.isEmpty { Text("Aucun avis reçu pour le moment.") }
                let n = AvisRecus.aAccuser(avis)
                if n > 0 { Text(n == 1 ? "Un avis attend votre confirmation." : "\(n) avis attendent votre confirmation.").font(Academie.police(.headline)) }
                ForEach(avis.prefix(30)) { a in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(a.libelle).font(Academie.police(.headline))
                        Text(AvisRecus.etat(a)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                        Text("Reçu : \(AvisRecus.canaux(a))").font(Academie.police(.footnote))
                        if a.accuseAttendu && !a.annule {
                            Button("J'ai pris connaissance") {
                                Task { await agir(recharger) { k in try await modele.client!.accuserAvis(a.avisId, cle: k) } intention: { AvisRecus.intention(a.avisId) } }
                            }
                            .buttonStyle(.borderless).disabled(envoi)
                            .accessibilityIdentifier("avis-accuser-\(a.avisId)")
                        } else if a.statut == "remis" && !a.annule {
                            Button("Marquer comme lu") {
                                Task { await agir(recharger) { k in try await modele.client!.ouvrirAvis(a.avisId, cle: k) } intention: { "avis-ouvrir:\(a.avisId)" } }
                            }
                            .buttonStyle(.borderless).disabled(envoi)
                            .accessibilityIdentifier("avis-lu-\(a.avisId)")
                        }
                        if let p = pourquoi[a.avisId] {
                            Text(AvisRecus.libelleRaison(p.raison)).font(Academie.police(.footnote))
                            Text("Envois : \(AvisRecus.libellesCanaux(p))").font(Academie.police(.footnote))
                        } else {
                            Button("Pourquoi ai-je reçu cela ?") { Task { await voirPourquoi(a.avisId) } }
                                .buttonStyle(.borderless).disabled(envoi)
                                .accessibilityIdentifier("avis-pourquoi-\(a.avisId)")
                        }
                    }
                }
                if avis.contains(where: { $0.statut == "remis" && !$0.accuseAttendu }) {
                    Button("Tout marquer comme lu") {
                        Task { await agir(recharger) { k in _ = try await modele.client!.toutMarquerLu(cle: k) } intention: { AvisRecus.intentionToutLu } }
                    }
                    .disabled(envoi)
                    .accessibilityIdentifier("avis-tout-lu")
                }
            }
        }
    }

    @MainActor
    private func agir(_ recharger: () -> Void, _ geste: @escaping (String) async throws -> Void, intention: () -> String) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            try await modele.cles.executer(intention(), famille: nil) { (k: String) async throws -> Void in try await geste(k) }
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }

    @MainActor
    private func voirPourquoi(_ id: String) async {
        envoi = true
        defer { envoi = false }
        do {
            pourquoi[id] = try await modele.client!.pourquoiAvis(id)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
