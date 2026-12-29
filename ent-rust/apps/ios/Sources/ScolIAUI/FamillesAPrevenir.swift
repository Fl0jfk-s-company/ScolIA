#if os(iOS)
import ScolIACore
import SwiftUI

// Socle 8 : familles à prévenir autrement et SMS reçus, pour la vie scolaire. Rien n'est gardé sur le téléphone.

let ecranFamillesAPrevenir = EcranDeclare(.famillesAPrevenir) { EcranFamillesAPrevenir(modele: $0.modele) }

struct EcranFamillesAPrevenir: View {
    let modele: AppModele
    @State private var version = 0
    @State private var erreur: String?

    var body: some View {
        List {
            if let e = erreur { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "avis-bilan#\(version)", charger: {
                Lecture(valeur: try await modele.client!.bilanAvis(), horsLigne: false, horodatage: Date())
            }) { b, _ in Text(FamillesAPrevenir.resume(b)) }
            Section("À prévenir autrement") {
                Chargeur(modele: modele, cle: "avis-a-prevenir#\(version)", charger: {
                    Lecture(valeur: try await modele.client!.famillesAPrevenir(), horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    if liste.isEmpty { Text("Personne à appeler.") }
                    ForEach(liste) { f in
                        VStack(alignment: .leading) {
                            Text(f.destinataire).font(.subheadline.bold())
                            Text([f.eleve, f.libelle, "avant le \(Individu.dateHeure(f.echeance))", f.enRetard ? "en retard" : nil].compactMap { $0 }.joined(separator: " · "))
                            Menu("Noter le résultat") {
                                ForEach(FamillesAPrevenir.resultats, id: \.0) { code, libelle in
                                    Button(libelle) {
                                        Task {
                                            await agir("appel-famille:\(f.id):\(code)") { k in try await modele.client!.noterResultatAppel(f.id, resultat: code, cle: k) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Section("SMS reçus") {
                Chargeur(modele: modele, cle: "avis-sms#\(version)", charger: {
                    Lecture(valeur: try await modele.client!.smsRecus(), horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucun SMS reçu.") }
                    ForEach(liste) { s in
                        VStack(alignment: .leading) {
                            Text("\(s.personne ?? s.expediteur) · \(Individu.dateHeure(s.recuLe))").font(.subheadline.bold())
                            Text(s.texte)
                            if s.traite {
                                Text("Traité").foregroundStyle(.secondary)
                            } else {
                                Button("Marquer traité") {
                                    Task { await agir("sms-traite:\(s.id)") { k in try await modele.client!.traiterSms(s.id, cle: k) } }
                                }.buttonStyle(.borderless)
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("Familles à prévenir")
        .masqueSiCapture()
    }

    @MainActor
    private func agir(_ intention: String, _ geste: @escaping (String) async throws -> Void) async {
        erreur = await executerGeste(modele, coupure: FamillesAPrevenir.messageCoupure) {
            try await modele.cles.executer(intention) { (k: String) in try await geste(k) }
        }
        version += 1
    }
}
#endif
