#if canImport(SwiftUI)
import ScolIACore
import SwiftUI

let ecranMaPrevention = EcranDeclare(.maPrevention) { EcranMaPrevention(modele: $0.modele) }
let ecranPassationsPrevention = EcranDeclare(.passationsPrevention) { EcranPassationsPrevention(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private let MESSAGE_ECHEC = "L'envoi a échoué : rouvrez l'écran pour vérifier avant de recommencer."

/// Le refus du serveur se lit tel quel (« Les familles de cette classe doivent être informées… ») ; une réponse perdue dit de vérifier.
@MainActor
private func messageEchec(_ e: Error, _ modele: AppModele) -> String? {
    switch e {
    case ErreurApi.nonAuthentifie:
        modele.sessionPerdue()
        return nil
    case ErreurApi.appliTropAncienne(let m):
        modele.miseAJourRequise = m
        return nil
    case ErreurApi.horsLigne: return MESSAGE_ECHEC
    default: return e.localizedDescription
    }
}

/// Famille : ce qui est prévu pour chaque enfant et l'opposition. Aucun cache.
struct EcranMaPrevention: View {
    let modele: AppModele
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        List {
            if let erreur { Text(erreur).foregroundStyle(.red) }
            Chargeur(modele: modele, cle: "prevention-famille-\(version)", charger: {
                direct(try await modele.client!.preventionFamille())
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun questionnaire n'est annoncé pour vos enfants.") }
                ForEach(liste, id: \.cle) { c in
                    carte(c)
                }
            }
        }
        .navigationTitle("Prévention")
        .masqueSiCapture()
    }

    private func carte(_ c: CampagneFamille) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("\(c.prenom) : \(Prevention.libelleNature(c.nature))").font(Academie.police(.headline))
            Text(Prevention.periode(c.passationDebut, c.passationFin)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
            Text(c.texte).font(Academie.police(.footnote))
            if c.opposee { Text("Une opposition à la participation est enregistrée.").foregroundStyle(.red) }
            if c.peutEcrire {
                Button(c.opposee ? "Retirer mon opposition" : "M'opposer à la participation de mon enfant") {
                    envoi = true
                    Task {
                        do {
                            try await modele.client!.preventionOpposer(campagne: c.campagneId, eleve: c.eleveId, opposer: !c.opposee)
                            erreur = nil
                        } catch {
                            erreur = messageEchec(error, modele)
                        }
                        envoi = false
                        version += 1
                    }
                }
                .disabled(envoi)
            }
        }
    }
}

/// Personne désignée : ses campagnes, puis les séances de l'une d'elles.
struct EcranPassationsPrevention: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "prevention-campagnes", charger: {
                direct(try await modele.client!.preventionCampagnes())
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune campagne ne vous concerne.") }
                ForEach(liste) { c in
                    NavigationLink {
                        EcranSeancesPrevention(modele: modele, campagne: c)
                    } label: {
                        VStack(alignment: .leading) {
                            Text(Prevention.libelleNature(c.nature)).font(Academie.police(.headline))
                            Text(Prevention.periode(c.passationDebut, c.passationFin)).font(Academie.police(.footnote))
                        }
                    }
                }
            }
        }
        .navigationTitle("Passations")
        .masqueSiCapture()
    }
}

private struct EcranSeancesPrevention: View {
    let modele: AppModele
    let campagne: CampagnePrevention
    @State private var version = 0

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "prevention-campagne-\(campagne.id)-\(version)", charger: {
                direct(try await modele.client!.preventionCampagne(campagne.id))
            }) { detail, _ in
                if detail.seances.isEmpty { Text("Aucune séance n'est prévue.") }
                ForEach(detail.seances) { s in
                    LigneSeancePrevention(modele: modele, campagne: detail.campagne, seance: s) { version += 1 }
                }
            }
        }
        .navigationTitle(Prevention.libelleNature(campagne.nature))
        .masqueSiCapture()
    }
}

private struct LigneSeancePrevention: View {
    let modele: AppModele
    let campagne: CampagnePrevention
    let seance: SeancePrevention
    let apres: () -> Void
    @State private var recueillis = ""
    @State private var nominatifs = ""
    @State private var preoccupants = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("\(seance.classe) · \(Recus.date(seance.prevueLe)) · \(Prevention.libelleEtat(seance.etat))").font(Academie.police(.headline))
            if !seance.opposes.isEmpty {
                Text("Ne pas proposer le questionnaire à : \(seance.opposes.joined(separator: ", "))").foregroundStyle(.red)
            }
            if let comptes = Prevention.comptes(seance) { Text(comptes) }
            if Prevention.aNoter(campagne, seance) {
                TextField("Réponses recueillies", text: $recueillis)
                TextField("Dont nominatives", text: $nominatifs)
                TextField("Dont préoccupantes", text: $preoccupants)
                if let erreur { Text(erreur).foregroundStyle(.red) }
                let corps = Prevention.faite(recueillis, nominatifs, preoccupants)
                Button("Séance faite") { if let corps { noter(corps) } }.disabled(envoi || corps == nil)
                Button("Séance reportée") { noter(EtatSeancePreventionBody(etat: "reportee")) }.disabled(envoi)
            }
        }
        .buttonStyle(.borderless)
    }

    private func noter(_ corps: EtatSeancePreventionBody) {
        envoi = true
        Task {
            do {
                try await modele.client!.preventionNoterSeance(seance.id, corps)
                erreur = nil
                apres()
            } catch {
                erreur = messageEchec(error, modele)
            }
            envoi = false
        }
    }
}
#endif
