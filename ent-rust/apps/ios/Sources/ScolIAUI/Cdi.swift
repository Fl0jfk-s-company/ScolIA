#if os(iOS)
import ScolIACore
import SwiftUI

let ecranCdi = EcranDeclare(.cdi) { EcranCdi(modele: $0.modele, espace: $0.espace) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// CDI (socle 45, BIB3), miroir de `Cdi.kt`. L'élève voit **ses** prêts (prolongation), ses réservations (annulation) et
/// cherche au catalogue pour réserver quand tout est sorti. La famille voit des nombres et une échéance, jamais un titre
/// (R-CDI3). Le comptoir reste sur le web. Rien n'est gardé hors ligne ; un refus du serveur se lit tel quel.
struct EcranCdi: View {
    let modele: AppModele
    let espace: Espace

    var body: some View {
        if espace.profil == .famille {
            AvecEnfants(modele: modele) { enfant in
                List {
                    Chargeur(modele: modele, cle: "cdi-enfant-\(enfant.id)", charger: { direct(try await modele.client!.pretsEnfantCdi(enfant.id)) }) { p, _ in
                        Ligne(titre: enfant.prenom, detail: Cdi.libelleFamille(p), droite: p.prochaineEcheance.map { "prochaine échéance \(Cdi.jour($0))" })
                        if p.enCours > 0 {
                            BoutonEnvoi(modele: modele, id: "cdi-titres-\(enfant.id)", libelle: "Demander les titres au documentaliste",
                                        intention: "cdi-titres:\(enfant.id)", fait: "Demande envoyée au documentaliste, qui vous répondra par la messagerie.") { k in
                                try await modele.client!.demanderTitresCdi(enfant.id, cle: k)
                            }
                        }
                    }
                    Chargeur(modele: modele, cle: "cdi-retards-\(enfant.id)", charger: { () async throws -> Lecture<[String]> in
                        do { return direct(try await modele.client!.titresEnRetardCdi(enfant.id)) } catch ErreurApi.introuvable { return direct([String]()) }
                    }) { titres, _ in
                        if !titres.isEmpty { Text("En retard depuis plus de trois semaines : \(titres.joined(separator: ", "))") }
                    }
                    ManuelsCdiVue(modele: modele, cle: enfant.id, titre: "Manuels de \(enfant.prenom)") { try await modele.client!.manuelsEnfantCdi(enfant.id) }
                    Text(Cdi.phraseViePrivee).font(Academie.police(.footnote))
                }
            }
            .navigationTitle("CDI")
        } else {
            MesPretsCdiVue(modele: modele, eleve: espace.profil == .eleve)
                .navigationTitle("CDI")
        }
    }
}

/// Manuels remis et accusé de réception ; rien tant qu'il n'y a ni manuel ni demande.
private struct ManuelsCdiVue: View {
    let modele: AppModele
    let cle: String
    let titre: String
    let lire: () async throws -> ManuelsEleveCdi

    var body: some View {
        Chargeur(modele: modele, cle: "cdi-manuels-\(cle)", charger: { direct(try await lire()) }) { m, _ in
            if !m.manuels.isEmpty || m.accuse != nil {
                Section(titre) {
                    ForEach(Array(m.manuels.enumerated()), id: \.offset) { _, x in Ligne(titre: x.titre, detail: x.codeBarres) }
                    if let a = m.accuse {
                        if m.manuels.isEmpty { ForEach(a.liste, id: \.self) { Text($0) } }
                        Text(Cdi.phraseAccuse(a)).font(Academie.police(.footnote))
                        if a.accuseLe == nil {
                            BoutonEnvoi(modele: modele, id: "cdi-manuels-\(cle)", libelle: "J'ai bien reçu ces manuels",
                                        intention: Cdi.intentionManuels(a.id), fait: "Merci, la réception est confirmée.") { k in
                                try await modele.client!.accuserManuelsCdi(a.id, cle: k)
                            }
                        }
                    }
                }
            }
        }
    }
}

private struct MesPretsCdiVue: View {
    let modele: AppModele
    let eleve: Bool
    @State private var version = 0
    @State private var message: String?
    @State private var saisie = ""
    @State private var code = ""

    var body: some View {
        let q = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        List {
            if eleve {
                ManuelsCdiVue(modele: modele, cle: "moi", titre: "Mes manuels") { try await modele.client!.mesManuelsCdi() }
            }
            Chargeur(modele: modele, cle: "cdi-moi-\(version)", charger: { direct(try await modele.client!.mesPretsCdi()) }) { m, _ in
                Section("Mes prêts") {
                    if let message { Text(message).font(Academie.police(.footnote)) }
                    if m.prets.isEmpty { Text("Aucun prêt en cours.") }
                    ForEach(Cdi.pretsTries(m.prets)) { p in
                        VStack(alignment: .leading) {
                            Ligne(titre: Cdi.libellePret(p), detail: Cdi.libelleEcheance(p))
                            action("Prolonger", id: "prolonge-\(p.id)", intention: Cdi.intentionProlongation(p.id)) { k in _ = try await modele.client!.prolongerPretCdi(p.id, cle: k) }
                        }
                    }
                }
                if !m.reservations.isEmpty {
                    Section("Mes réservations") {
                        ForEach(m.reservations) { r in
                            VStack(alignment: .leading) {
                                Ligne(titre: r.titre ?? "Document", detail: Cdi.libelleReservation(r))
                                action("Annuler la réservation", id: "annule-\(r.id)", intention: Cdi.intentionAnnulation(r.id)) { k in try await modele.client!.annulerReservationCdi(r.id, cle: k) }
                            }
                        }
                    }
                }
            }
            // CDI-195, 196 : rien si aucun créneau n'est réservable.
            if eleve {
                Chargeur(modele: modele, cle: "cdi-places-\(version)", charger: { direct(try await modele.client!.placesCdi()) }) { l, _ in
                    if !l.isEmpty {
                        Section("Réserver ma place au CDI") {
                            ForEach(l, id: \.jourEtHeure) { p in
                                VStack(alignment: .leading) {
                                    Ligne(titre: Cdi.libellePlace(p), detail: Cdi.detailPlace(p))
                                    if let venue = p.maVenue {
                                        action("Annuler ma place", id: "place-annule-\(venue)", intention: "cdi-place-annule:\(venue)") { k in try await modele.client!.annulerPlaceCdi(venue, cle: k) }
                                    } else if p.empechement == nil {
                                        action("Réserver", id: "place-\(p.jourEtHeure)", intention: Cdi.intentionPlace(p)) { k in try await modele.client!.reserverPlaceCdi(p, cle: k) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // CDI-161 : montré seulement si l'établissement accepte les demandes au téléphone.
            Chargeur(modele: modele, cle: "cdi-demandes-\(version)", charger: {
                let c = modele.client!
                let demandes: [DemandePretCdi]? = try await c.reglagePretMobileCdi().pretMobile ? try await c.mesDemandesPretCdi() : nil
                return direct(demandes)
            }) { demandes, _ in
                if let demandes {
                    Section("Emprunter un document") {
                        ForEach(demandes) { d in Ligne(titre: d.titre, detail: Cdi.libelleDemande(d)) }
                        TextField("Le code-barres du document", text: $code)
                            .autocorrectionDisabled()
                            .frame(minHeight: 44)
                            .accessibilityIdentifier("cdi-code")
                        let saisi = code.trimmingCharacters(in: .whitespacesAndNewlines)
                        if !saisi.isEmpty {
                            action("Demander le prêt", id: "demander-pret", intention: Cdi.intentionDemande(saisi)) { k in _ = try await modele.client!.demanderPretCdi(saisi, cle: k) }
                        }
                    }
                }
            }
            Chargeur(modele: modele, cle: "cdi-infos", charger: { direct(try await modele.client!.infosCdi()) }) { i, _ in
                if !i.reglement.isEmpty {
                    Section("Règlement du CDI") { Text(i.reglement) }
                }
                if !i.ressources.isEmpty {
                    Section("Liens utiles") {
                        ForEach(i.ressources) { r in
                            if r.adresse.hasPrefix("https://"), let url = URL(string: r.adresse) {
                                Link(r.titre, destination: url).frame(minHeight: 44)
                            }
                        }
                    }
                }
            }
            Section("Chercher au catalogue") {
                TextField("Un titre, un auteur", text: $saisie)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("cdi-recherche")
            }
            if q.count >= 2 {
                Chargeur(modele: modele, cle: "cdi-notices-\(q)", charger: { direct(try await modele.client!.chercherNoticesCdi(q)) }) { l, _ in
                    Section {
                        if l.isEmpty { Text("Aucun document ne correspond.") }
                        ForEach(l) { n in
                            VStack(alignment: .leading) {
                                Ligne(titre: n.titre, detail: n.auteurs.map { "\($0.prenom ?? "") \($0.nom)".trimmingCharacters(in: .whitespaces) }.joined(separator: ", "), droite: Cdi.libelleDisponibilite(n))
                                if Cdi.reservable(n) {
                                    action("Réserver", id: "reserve-\(n.id)", intention: Cdi.intentionReservation(n.id)) { k in _ = try await modele.client!.reserverNoticeCdi(n.id, cle: k) }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// Bouton d'écriture : une intention, une clé d'idempotence ; le refus du serveur est lu tel quel.
    private func action(_ libelle: String, id: String, intention: String, _ appel: @escaping (String) async throws -> Void) -> some View {
        Button(libelle) {
            Task {
                do {
                    _ = try await modele.cles.executer(intention) { k in try await appel(k) }
                    message = nil
                } catch ErreurApi.nonAuthentifie {
                    modele.sessionPerdue()
                } catch ErreurApi.appliTropAncienne(let m) {
                    modele.miseAJourRequise = m
                } catch {
                    message = error.localizedDescription
                }
                version += 1
            }
        }
        .frame(minHeight: 44)
        .accessibilityIdentifier(id)
    }
}
#endif
