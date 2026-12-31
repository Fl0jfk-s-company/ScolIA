#if os(iOS)
import ScolIACore
import SwiftUI

let ecranCalendrier = EcranDeclare(.calendrier) { EcranCalendrier(modele: $0.modele, espace: $0.espace) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Aujourd'hui (`AAAA-MM-JJ`, fuseau de l'appareil), comme les autres écrans.
private func jourCourant() -> String {
    let f = DateFormatter()
    f.calendar = Calendar(identifier: .iso8601)
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: Date())
}

private func plageCourante() -> (du: String, au: String) {
    let j = jourCourant()
    return AgendaMobile.plage(depuis: j) ?? (j, j)
}

// MARK: - Agenda (socle 19)

/// Miroir de `Agenda.kt` : événements, rendez-vous, cours et échéances des quatorze prochains jours, déjà minimisés par le
/// serveur (R-AG5). La famille voit l'agenda de l'enfant choisi ; un événement publié se détaille et reçoit une réponse.
/// Créer, publier ou annuler : sur le web (D-003). Aucune lecture ne passe par le cache hors ligne (vie privée).
struct EcranCalendrier: View {
    let modele: AppModele
    let espace: Espace
    @State private var aLAccueil = false

    var body: some View {
        switch espace.profil {
        case .famille: AvecEnfants(modele: modele, rubrique: "emploi_du_temps") { Calendrier(modele: modele, eleveId: $0.id) }
        case .eleve: Calendrier(modele: modele, eleveId: nil)
        case .personnel:
            // Personnel : la réservation de salles part de l'agenda (le serveur juge les droits).
            Calendrier(modele: modele, eleveId: nil)
                .toolbar {
                    NavigationLink("Réserver une salle") { EcranSalles(modele: modele) }
                    // Montré à qui en a le droit seulement ; le serveur le revérifie.
                    if aLAccueil { NavigationLink("Accueil du jour") { EcranAccueilJour(modele: modele) } }
                }
                .task {
                    let droits = (try? await modele.client!.mesDroits()) ?? []
                    aLAccueil = droits.contains { $0.action == AccueilMobile.droit }
                }
        }
    }
}

private struct Calendrier: View {
    let modele: AppModele
    let eleveId: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "agenda-\(eleveId ?? "moi")", charger: {
                let p = plageCourante()
                return direct(try await modele.client!.agenda(du: p.du, au: p.au, eleveId: eleveId))
            }) { vue, _ in
                if let absentes = AgendaMobile.sourcesAbsentes(vue) { Text(absentes).font(Academie.police(.footnote)).foregroundStyle(.red) }
                let jours = AgendaMobile.parJour(vue)
                if jours.isEmpty { Text("Rien de prévu dans les \(AgendaMobile.joursAffiches) prochains jours.") }
                ForEach(jours, id: \.jour) { groupe in
                    Section(AgendaMobile.titreJour(groupe.jour)) {
                        ForEach(groupe.elements) { e in
                            if AgendaMobile.ouvrable(e), let id = e.identifiant {
                                NavigationLink {
                                    DetailEvenement(modele: modele, id: id)
                                } label: {
                                    Ligne(titre: e.titre, detail: AgendaMobile.detailLigne(e))
                                        .accessibilityElement(children: .combine)
                                }
                            } else {
                                Ligne(titre: e.titre, detail: AgendaMobile.detailLigne(e), droite: AgendaMobile.libelleNature(e.source))
                                    .accessibilityElement(children: .combine)
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("Agenda")
        .masqueSiCapture()
    }
}

private struct DetailEvenement: View {
    let modele: AppModele
    let id: String
    @State private var maj: EvenementAgenda?
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "evenement-\(id)", charger: { direct(try await modele.client!.evenementAgenda(id)) }) { charge, _ in
                contenu(maj ?? charge)
            }
        }
        .navigationTitle("Agenda")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
    }

    @ViewBuilder
    private func contenu(_ e: EvenementAgenda) -> some View {
        Section {
            Text(e.titre).font(Academie.police(.headline))
            if e.statut == "annule" {
                Text("Événement annulé" + (e.motifAnnulation.flatMap { $0.isEmpty ? nil : " : \($0)" } ?? "")).foregroundStyle(.red)
            }
            let quand = [AgendaMobile.titreJour(e.jour), AgendaMobile.horaire(entiere: e.journeeEntiere, jour: e.jour, jourFin: e.jourFin, debut: e.heureDebut, fin: e.heureFin), e.lieu ?? ""]
                .filter { !$0.isEmpty }.joined(separator: " · ")
            Text(quand)
            if let o = e.organisateurNom, !o.isEmpty { Text("Organisé par \(o)") }
            if let d = e.description, !d.isEmpty { Text(d) }
            if e.nbOui + e.nbNon + e.nbPeutEtre + e.nbEnAttente > 0 {
                Text("\(e.nbOui) oui · \(e.nbPeutEtre) peut-être · \(e.nbNon) non · \(e.nbEnAttente) en attente").font(Academie.police(.footnote)).foregroundStyle(.secondary)
            }
        }
        if let err = erreur { MessageErreur(texte: err) }
        if AgendaMobile.peutRepondre(e) {
            Section(AgendaMobile.libelleReponse(e.maReponse) ?? "Votre réponse") {
                ForEach(ReponseAgenda.allCases) { r in
                    Button {
                        lancer(AgendaMobile.intentionReponse(id, r), famille: "agenda-reponse:\(id):") { k in try await modele.client!.repondreInvitation(id, r, cle: k) }
                    } label: {
                        HStack {
                            Text(r.libelle)
                            Spacer()
                            if e.maReponse == r.code { Image(systemName: "checkmark").accessibilityLabel("choisie") }
                        }
                    }
                    .disabled(envoi)
                }
            }
        }
        if let k = e.coupon, AgendaMobile.peutRepondre(e) {
            Section(k.question) {
                ForEach(Array(k.choix.enumerated()), id: \.offset) { i, libelle in
                    Button {
                        lancer(AgendaMobile.intentionCoupon(id, i + 1), famille: "agenda-coupon:\(id):") { cle in try await modele.client!.repondreCoupon(id, choix: i + 1, cle: cle) }
                    } label: {
                        HStack {
                            Text(libelle)
                            Spacer()
                            if k.monChoix == i + 1 { Image(systemName: "checkmark").accessibilityLabel("choisi") }
                        }
                    }
                    .disabled(envoi)
                }
            }
        }
    }

    private func lancer(_ intention: String, famille: String, _ appel: @escaping (String) async throws -> EvenementAgenda) {
        erreur = nil
        envoi = true
        Task { @MainActor in
            defer { envoi = false }
            do {
                maj = try await modele.cles.executer(intention, famille: famille) { k in try await appel(k) }
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch is CancellationError {
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

// MARK: - Cahier de textes : à faire (socle 20)

/// Miroir de `TravauxAFaire` (Android) : l'élève coche « fait » (le serveur refuse le compte d'une famille : elle lit
/// seulement) ; un travail à rendre en ligne se remet sur le web.
struct TravauxAFaireSection: View {
    let modele: AppModele
    let eleveId: String?
    let peutCocher: Bool
    @State private var erreur: String?
    @State private var rechargement = 0
    @State private var enCours = false

    var body: some View {
        Section("À faire") {
            Chargeur(modele: modele, cle: "travaux-\(eleveId ?? "moi")#\(rechargement)", charger: {
                let p = plageCourante()
                return direct(try await modele.client!.travauxAFaire(du: p.du, au: p.au, eleveId: eleveId))
            }) { liste, _ in
                if liste.isEmpty { Text("Rien à faire pour les prochains jours.") }
                ForEach(AgendaMobile.trier(liste)) { a in
                    ligne(a)
                    if peutCocher, let id = a.travail.exercicesTravailId {
                        NavigationLink("Faire les exercices en ligne") { ExercicesDuTravailEcran(modele: modele, travailId: id) }
                            .accessibilityIdentifier("exercices-\(a.travail.id)")
                    }
                    ForEach(a.travail.pieces) { p in
                        NavigationLink("Ouvrir \(p.nom)") {
                            VisionneuseFichier(modele: modele, nom: p.nom, mimeType: p.mimeType) {
                                try await modele.client!.octetsPieceTravail(p.id)
                            }
                        }
                        .accessibilityIdentifier("piece-\(p.id)")
                    }
                }
                if let e = erreur { MessageErreur(texte: e) }
            }
        }
    }

    @ViewBuilder
    private func ligne(_ a: TravailAFaire) -> some View {
        let t = a.travail
        let corps = [t.titre, t.consigne].filter { !$0.isEmpty }.joined(separator: "\n")
        let contenu = VStack(alignment: .leading, spacing: 2) {
            Text("\(t.matiereLibelle) · pour le \(dateFr(t.pourLe))")
            if !corps.isEmpty { Text(corps).font(Academie.police(.subheadline)).foregroundStyle(.secondary) }
            let detail = AgendaMobile.detailTravail(a)
            if !detail.isEmpty { Text(detail).font(Academie.police(.footnote)) }
            if AgendaMobile.remiseSurLeWeb(a) { Text("À rendre en ligne : ouvrez ScolIA sur un ordinateur.").font(Academie.police(.footnote)) }
        }
        if peutCocher {
            Button { if !enCours { basculer(a) } } label: {
                HStack {
                    Image(systemName: a.fait ? "checkmark.circle.fill" : "circle")
                    contenu
                }
            }
            .accessibilityElement(children: .combine)
            .accessibilityValue(a.fait ? "fait" : "à faire")
            .accessibilityAddTraits(.isButton)
        } else {
            HStack {
                contenu
                Spacer()
                if a.fait { Text("Fait").font(Academie.police(.headline)) }
            }
            .accessibilityElement(children: .combine)
        }
    }

    private func basculer(_ a: TravailAFaire) {
        erreur = nil
        enCours = true
        let fait = !a.fait
        Task { @MainActor in
            defer { enCours = false }
            do {
                try await modele.cles.executer(AgendaMobile.intentionFait(a.travail.id, fait), famille: "cahier-fait:\(a.travail.id):") { k in
                    try await modele.client!.marquerTravailFait(a.travail.id, fait: fait, cle: k)
                }
                rechargement += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch is CancellationError {
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Cahier de textes de l'élève ou de l'enfant, précédé des travaux à faire.
struct CahierDeLEnfant: View {
    let modele: AppModele
    let eleveId: String?
    let peutCocher: Bool

    var body: some View {
        List {
            TravauxAFaireSection(modele: modele, eleveId: eleveId, peutCocher: peutCocher)
            Section("Cahier de textes") {
                let chemin = Chemins.cahierEleve(eleveId, jour: jourCourant())
                Chargeur(modele: modele, cle: chemin, charger: { try await modele.lecteur!.lire(chemin, [SeanceCahier].self) }) { liste, _ in
                    SeancesSaisies(liste: liste)
                }
            }
        }
        .masqueSiCapture()
    }
}

// MARK: - Emploi du temps : changements (socle 10)

/// Cours annulés, remplacés, déplacés ou changés de salle dans les quatorze prochains jours (élève, famille).
struct ChangementsEdtSection: View {
    let modele: AppModele
    let eleveId: String

    var body: some View {
        Chargeur(modele: modele, cle: "changements-\(eleveId)", charger: {
            let p = plageCourante()
            return direct(try await modele.client!.changementsEdt(eleveId: eleveId, du: p.du, au: p.au))
        }) { liste, _ in
            let avenir = AgendaMobile.changementsAVenir(liste, aujourdhui: jourCourant())
            if !avenir.isEmpty {
                Section("Changements à venir") {
                    ForEach(avenir) { c in
                        Ligne(titre: "\(AgendaMobile.titreJour(c.jour)) · \(AgendaMobile.libelleChangement(c))", detail: AgendaMobile.detailChangement(c))
                            .accessibilityElement(children: .combine)
                    }
                }
            }
        }
    }
}
#endif
