#if os(iOS)
import ScolIACore
import SwiftUI

/// Compétences de l'enfant (socle 22), miroir de `CompetencesFamille.kt`, en lecture seule : positionnements publiés,
/// du plus récent au plus ancien.
struct EcranCompetences: View {
    let modele: AppModele

    var body: some View {
        AvecEnfants(modele: modele, rubrique: "notes") { enfant in
            List {
                Chargeur(modele: modele, cle: "competences-\(enfant.id)", charger: {
                    Lecture(valeur: CompetencesFamille.ordonner(try await modele.client!.positionnementsEleve(enfant.id)), horsLigne: false, horodatage: Date())
                }) { l, _ in
                    if l.isEmpty { Text("Aucun positionnement publié pour \(enfant.prenom).") }
                    ForEach(l) { p in
                        Ligne(titre: p.elementLibelle, detail: CompetencesFamille.detail(p), droite: CompetencesFamille.resultat(p))
                    }
                }
                BilansFamille(modele: modele, eleveId: enfant.id)
                Section { Text(CompetencesFamille.mention).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            }
        }
        .navigationTitle("Compétences")
        .masqueSiCapture()
    }
}

/// Bilans de fin de cycle arrêtés, avec la prise de connaissance du responsable.
struct BilansFamille: View {
    let modele: AppModele
    let eleveId: String
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Chargeur(modele: modele, cle: "bilans-\(eleveId)", charger: {
            Lecture(valeur: try await modele.client!.bilansCycle(eleveId), horsLigne: false, horodatage: Date())
        }) { bilans, recharger in
            ForEach(bilans) { b in
                Section("\(BilansCycle.titre), cycle \(b.cycle)") {
                    ForEach(b.composantes, id: \.composante) { c in
                        Ligne(titre: BilansCycle.libelleComposante(c.composante), detail: BilansCycle.libelleNiveau(c.niveau))
                    }
                    Text(b.synthese)
                    if b.prisConnaissance == true {
                        Text(BilansCycle.pris).foregroundStyle(.secondary)
                    } else {
                        Button(BilansCycle.bouton) { prendre(b.id, recharger) }.disabled(envoi)
                    }
                    if let e = erreur { MessageErreur(texte: e) }
                }
            }
        }
    }

    private func prendre(_ bilan: String, _ recharger: @escaping () -> Void) {
        envoi = true
        erreur = nil
        Task { @MainActor in
            do {
                try await modele.client!.bilanPrendreConnaissance(eleveId, bilan: bilan)
                recharger()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
            envoi = false
        }
    }
}

/// Écran du module (registre).
let ecranCompetences = EcranDeclare(.competences) { EcranCompetences(modele: $0.modele) }
#endif
