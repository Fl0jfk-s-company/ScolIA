#if os(iOS)
import ScolIACore
import SwiftUI

// Inclusion (socle 35, IN10b), miroir de `InclusionIn10b.kt` (écrans). Mêmes règles que l'IN10a : santé indirecte, lecture à
// chaque ouverture auprès du serveur (jamais le cache hors ligne), aucun rafraîchissement automatique (chaque lecture est
// tracée), 403 et 404 sans oracle, contenu masqué pendant une recopie d'écran.

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// 403 et 404 : pas d'oracle d'existence, une liste vide.
private func sansOracle<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

// MARK: - Personnel : élèves à aménagement

struct EcranElevesAmenages: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "eleves-amenages", charger: { direct(try await sansOracle([EleveAmenage]()) { try await modele.client!.mesElevesAmenages() }) }) { liste, recharger in
                if liste.isEmpty { Text("Aucun élève à aménagement.") }
                let aOuvrir = InclusionIn10b.aOuvrir(liste)
                if aOuvrir > 0 {
                    Text(aOuvrir == 1 ? "1 élève dont vous n'avez pas pris connaissance." : "\(aOuvrir) élèves dont vous n'avez pas pris connaissance.")
                        .font(Academie.police(.subheadline))
                }
                ForEach(liste) { e in
                    VStack(alignment: .leading) {
                        Ligne(titre: InclusionIn10b.nomComplet(e), detail: detail(e), droite: e.lu ? "Lu" : "À lire")
                        // L'ouverture vaut accusé de lecture : confirmation avant, liste mise à jour après (une touche, une lecture tracée).
                        BoutonAmenagements(modele: modele, eleveId: e.eleveId, nom: InclusionIn10b.nomComplet(e),
                                           libelle: e.lu ? "Relire" : "Prendre connaissance", apres: recharger)
                    }
                }
            }
        }
        .navigationTitle("Élèves à aménagement")
        .masqueSiCapture()
    }

    private func detail(_ e: EleveAmenage) -> String? {
        let mesures = e.mesures.map(\.libelle).joined(separator: ", ")
        let d = [e.classe, mesures.isEmpty ? nil : mesures].compactMap { $0 }.joined(separator: " — ")
        return d.isEmpty ? nil : d
    }
}

// MARK: - Famille et élève : convocations

struct EcranMesConvocations: View {
    let modele: AppModele
    private let langue = InclusionIn10b.langueDemandee(Locale.current.language.languageCode?.identifier)

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "mes-convocations-\(langue ?? "fr")", charger: { direct(try await sansOracle([MaConvocation]()) { try await modele.client!.mesConvocations(langue: langue) }) }) { liste, _ in
                if liste.isEmpty { Text("Aucune convocation.") }
                ForEach(liste) { c in Convocation(modele: modele, c: c, langue: langue) }
            }
        }
        .navigationTitle("Convocations")
        .masqueSiCapture()
    }
}

private struct Convocation: View {
    let modele: AppModele
    let c: MaConvocation
    let langue: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Ligne(titre: "\(InclusionIn10b.libelleNature(c.nature)) — \(c.prenom) \(c.nom)",
                  detail: [InclusionIn10b.quand(c, dateFr: dateFr), c.lieu].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "),
                  droite: InclusionIn10b.libelleStatut(c.statut))
            Text("Vous êtes convoqué en tant que : \(InclusionIn10b.libelleQualite(c.qualite))").font(Academie.police(.caption))
            // Texte traduit générique (sans donnée d'élève), uniquement dans la langue demandée, avec la mention de référence.
            if let m = InclusionIn10b.traductionAffichable(c, langue: langue) {
                Text(m.texte).padding(.top, 4)
                Text(InclusionIn10b.mentionTraduction).font(Academie.police(.caption))
            }
            // Relevé codé d'une réunion diffusée : jamais le compte rendu.
            if let r = c.releve, !r.isEmpty {
                Text("Décisions prises").font(Academie.police(.subheadline).bold())
                ForEach(Array(r.enumerated()), id: \.offset) { _, d in Text("• \(InclusionIn10b.libelleDecision(d))") }
            }
            if c.accuseConvocation != true {
                BoutonEnvoi(modele: modele, id: "convocation-accuse-\(c.reunionId)", libelle: "J'ai bien reçu la convocation",
                            intention: "convocation-accuse:\(c.reunionId)", fait: "Réception notée.") { k in
                    try await modele.client!.accuserConvocation(c.reunionId, objet: "convocation", cle: k)
                }
            }
            if c.releve != nil, c.accuseReleve != true {
                BoutonEnvoi(modele: modele, id: "releve-accuse-\(c.reunionId)", libelle: "J'ai pris connaissance du relevé",
                            intention: "releve-accuse:\(c.reunionId)", fait: "Réception notée.") { k in
                    try await modele.client!.accuserConvocation(c.reunionId, objet: "releve", cle: k)
                }
            }
        }
    }
}
#endif
