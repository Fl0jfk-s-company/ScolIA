#if os(iOS)
import ScolIACore
import SwiftUI

// Voyages et sorties (socle 42), miroir de `Voyages.kt`. L'argent et la validation restent sur le web ; le fil, la carte
// d'assistance, l'espace famille et les signatures ont leurs écrans (`VoyagesFil`, `VoyagesEquipe`, `VoyagesEspaceFamille`). Famille : « mon enfant » seulement. Encadrant : les sorties que je porte
// ou que j'encadre. Se gardent hors ligne la fiche d'appel d'étape (AppelsVoyage) et les fiches d'urgence (FichesSecours) ; un 403 ou un 404 se lit « aucune information ».

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

let ecranVoyages = EcranDeclare(.voyages) { EcranVoyages(modele: $0.modele) }

let ecranMaPartVoyage = EcranDeclare(.maPartVoyage) { EcranMaPartVoyage(modele: $0.modele) }

struct EcranVoyages: View {
    let modele: AppModele

    var body: some View {
        List { VoyagesEncadrant(modele: modele) }
            .navigationTitle("Voyages")
    }
}

struct EcranMaPartVoyage: View {
    let modele: AppModele

    var body: some View {
        List { VoyagesFamille(modele: modele) }
            .navigationTitle("Ma part et le journal")
    }
}

// MARK: - Famille et élève

private struct VoyagesFamille: View {
    let modele: AppModele

    var body: some View {
        Chargeur(modele: modele, cle: "voyages-famille", charger: {
            direct(try await ouvertSinon([SortieFamille]()) { try await modele.client!.sortiesFamille() })
        }) { voyages, _ in
            Section("Voyages et sorties") {
                if voyages.isEmpty { Text("Aucun voyage à afficher.") }
                ForEach(voyages) { v in
                    VStack(alignment: .leading, spacing: 4) {
                        Ligne(titre: "\(v.titre) · \(v.enfantPrenom)", detail: "\(Voyages.periode(v.debut, v.fin)) · \(Voyages.lieu(v.destination, v.destinationLibelle))",
                              droite: Sorties.libelleParticipant(v.etatParticipant))
                        Text(Voyages.libelleEtat(v.etat)).font(Academie.police(.footnote))
                        if let rv = v.pointRendezVous, !rv.isEmpty { Text("Rendez-vous : \(rv)") }
                        PartDuVoyage(modele: modele, sortieId: v.sortieId)
                    }
                    NavigationLink("Informations, réponses et documents · \(v.enfantPrenom)") {
                        EcranSortieEnFamille(modele: modele, id: v.sortieId)
                    }
                }
                if !voyages.isEmpty { Text("L'autorisation se signe dans « Sorties : autorisations » ; les paiements se font sur le web.").font(Academie.police(.footnote)) }
            }
            if !voyages.isEmpty { JournalDesVoyages(modele: modele) }
        }
    }
}

private struct PartDuVoyage: View {
    let modele: AppModele
    let sortieId: String

    var body: some View {
        Chargeur(modele: modele, cle: "part-\(sortieId)", charger: {
            direct(try await ouvertSinon([MaPartVoyage]()) { try await modele.client!.partVoyage(sortieId) })
        }) { parts, _ in
            ForEach(Array(parts.enumerated()), id: \.offset) { _, p in
                VStack(alignment: .leading) {
                    Ligne(titre: "Ma part · \(p.elevePrenom)", detail: "Versé \(Voyages.euros(p.verseCentimes)) sur \(Voyages.euros(p.partCentimes))", droite: Voyages.libelleReste(p))
                    if let e = Voyages.prochaineEcheance(p, aujourdhui: Restauration.iso(Date())) {
                        Text("Prochaine échéance : \(dateFr(e.date)) · \(Voyages.euros(e.centimes))").font(Academie.police(.footnote))
                    }
                }
            }
        }
    }
}

private struct JournalDesVoyages: View {
    let modele: AppModele

    var body: some View {
        Chargeur(modele: modele, cle: "journal-voyages", charger: {
            direct(try await ouvertSinon([JournalVoyageFamille]()) { try await modele.client!.journalVoyagesFamille() })
        }) { journaux, _ in
            ForEach(journaux.filter { !$0.publications.isEmpty }) { j in
                Section("Journal · \(j.titre)") {
                    Text(j.auteur).font(Academie.police(.footnote))
                    ForEach(j.publications) { p in
                        PublicationDuFil(modele: modele, sortieId: j.sortieId, publication: p)
                    }
                }
            }
        }
    }
}

// MARK: - Encadrant

private struct VoyagesEncadrant: View {
    let modele: AppModele

    var body: some View {
        FichesSecoursGardees(modele: modele)
        AppelsEtapeVoyage(modele: modele)
        Chargeur(modele: modele, cle: "voyages-encadrant", charger: {
            direct(try await ouvertSinon([VoyageResume]()) { try await modele.client!.voyagesAVenir() })
        }) { liste, _ in
            Section("Mes voyages et sorties à venir") {
                if liste.isEmpty { Text("Aucun voyage à afficher.") }
                ForEach(Voyages.mesVoyagesDabord(liste)) { v in
                    let titre = v.titre + (v.estPorteur ? " · je porte" : "")
                    let detail = "\(Voyages.periode(v.debut, v.fin)) · \(Voyages.lieu(v.destination, v.destinationLibelle))"
                    if v.accesDetail {
                        NavigationLink {
                            DetailEncadrant(modele: modele, id: v.id, titre: v.titre)
                        } label: {
                            Ligne(titre: titre, detail: detail, droite: Voyages.libelleEtat(v.etat))
                        }
                        .accessibilityIdentifier("voyage-\(v.id)")
                    } else {
                        Ligne(titre: titre, detail: detail, droite: Voyages.libelleEtat(v.etat))
                    }
                    // Le serveur juge : porteur, responsable ou encadrant de la sortie, prête ou en cours.
                    if AppelsVoyage.appelPossible(v) { TelechargerFichesSecours(modele: modele, sortieId: v.id) }
                }
                Text("La validation, l'argent, la liste des participants et les pièces jointes se gèrent sur le web.").font(Academie.police(.footnote))
            }
        }
    }
}

private struct DetailEncadrant: View {
    let modele: AppModele
    let id: String
    let titre: String

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "voyage-\(id)", charger: {
                direct(try await ouvertSinon(DetailVoyage?.none) { try await modele.client!.detailVoyage(id) })
            }) { (d: DetailVoyage?, _) in
                if let d {
                    if let o = d.sortie.objectifs, !o.isEmpty { Text("Objectifs : \(o)") }
                    Ligne(titre: "Départ", detail: Voyages.jourHeure(d.sortie.debut))
                    Ligne(titre: "Retour", detail: Voyages.jourHeure(d.sortie.fin))
                    if let rv = d.sortie.pointRendezVous, !rv.isEmpty { Ligne(titre: "Rendez-vous", detail: rv) }
                    if let t = d.sortie.consignesTransport, !t.isEmpty { Ligne(titre: "Consignes de transport", detail: t) }
                    Ligne(titre: "Porteur", detail: d.porteurNom, droite: "\(d.nbInscrits) inscrit\(d.nbInscrits > 1 ? "s" : "")")
                    ForEach(d.encadrants) { e in
                        Ligne(titre: "\(e.prenom ?? "") \(e.nom)".trimmingCharacters(in: .whitespaces), detail: Voyages.libelleRoleEncadrant(e.role))
                    }
                    NavigationLink("Fil du voyage") { EcranFilVoyage(modele: modele, id: id) }
                    NavigationLink("Carte d'assistance") { EcranCarteAssistance(modele: modele, id: id) }
                    if d.peutSuivreSignatures {
                        NavigationLink("Suivi des signatures") { EcranSuiviSignatures(modele: modele, id: id) }
                        NavigationLink("Participants et pièces d'identité") { EcranParticipantsPieces(modele: modele, id: id) }
                    }
                } else {
                    Text("Information non disponible.")
                }
            }
        }
        .navigationTitle(titre)
    }
}
#endif
