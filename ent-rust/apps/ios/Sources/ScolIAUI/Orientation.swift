#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranOrientation = EcranDeclare(.orientation) { EcranOrientation(modele: $0.modele, profil: $0.espace.profil, eleveId: $0.me.eleveId) }

/// Orientation (socle 37) : l'élève, ou la famille pour chacun de ses enfants, suit la rencontre obligatoire et les
/// entretiens d'orientation. Les points abordés ne sont jamais montrés ; les suites seulement si l'équipe les a partagées.
/// Écritures : la famille confirme la date proposée ou la décline avec un motif ; l'élève écrit dans son carnet (le serveur juge). Les fiches de dialogue (vœux, signature, décision) sont en tête. 403 et 404 sans oracle.
struct EcranOrientation: View {
    let modele: AppModele
    let profil: Profil
    let eleveId: String?

    var body: some View {
        Group {
            if profil == .famille {
                // La liste est à l'intérieur : dans l'autre sens, toutes les sections se tassaient en une seule rangée centrée.
                AvecEnfants(modele: modele) { e in
                    List {
                        SectionFichesDialogue(modele: modele)
                        SuiviOrientation(modele: modele, profil: profil, eleve: e.id)
                    }
                }
            } else {
                List {
                    if profil == .personnel {
                        EncadrementsOrientationVue(modele: modele)
                    } else {
                        SectionFichesDialogue(modele: modele)
                        if let id = eleveId {
                            SuiviOrientation(modele: modele, profil: profil, eleve: id)
                        } else {
                            Text("Aucun suivi d'orientation pour ce compte.")
                        }
                    }
                }
            }
        }
        .navigationTitle("Orientation")
    }
}

private struct SuiviOrientation: View {
    let modele: AppModele
    let profil: Profil
    let eleve: String
    @State private var version = 0

    var body: some View {
        ActivitesOrientationVue(modele: modele, profil: profil, eleve: eleve)
        Section("Rencontre obligatoire") {
            Chargeur(modele: modele, cle: "orientation-rencontres-\(eleve)-\(version)", charger: {
                do { return direct(try await modele.client!.rencontresOrientation(eleve)) }
                catch ErreurApi.interdit { return direct([RencontreOrientation]()) }
                catch ErreurApi.introuvable { return direct([RencontreOrientation]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune rencontre prévue.") }
                ForEach(liste) { r in
                    Ligne(titre: Orientation.libelleRencontre(r.etat),
                          detail: [(r.faiteLe ?? r.prevueLe).map { dateFr($0) }, r.motif].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "))
                    if Orientation.repondable(r, profil: profil) {
                        ReponseRencontre(modele: modele, rencontre: r) { version += 1 }
                    }
                }
            }
        }
        Section("Entretiens d'orientation") {
            Chargeur(modele: modele, cle: "orientation-entretiens-\(eleve)", charger: {
                do { return direct(try await modele.client!.entretiensOrientation(eleve)) }
                catch ErreurApi.interdit { return direct([EntretienOrientation]()) }
                catch ErreurApi.introuvable { return direct([EntretienOrientation]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun entretien.") }
                ForEach(liste) { e in
                    Ligne(titre: e.motif,
                          detail: [(e.tenuLe ?? e.prevuLe).map { dateFr($0) }, e.lieu, Orientation.suitesVisibles(e).map { "Suites : \($0)" }]
                              .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "),
                          droite: Orientation.libelleEntretien(e.etat))
                }
            }
        }
        Section("Carnet d'orientation") {
            Chargeur(modele: modele, cle: "orientation-carnet-\(eleve)-\(version)", charger: {
                do { return direct(try await modele.client!.carnetOrientation(profil == .eleve ? nil : eleve)) }
                catch ErreurApi.interdit { return direct([EntreeCarnetOrientation]()) }
                catch ErreurApi.introuvable { return direct([EntreeCarnetOrientation]()) }
            }) { liste, _ in
                if liste.isEmpty { Text(profil == .eleve ? "Ton carnet est vide." : "Aucune entrée partagée avec la famille.") }
                ForEach(liste) { c in
                    Ligne(titre: c.titre,
                          detail: [Orientation.libelleNatureCarnet(c.nature), Orientation.libelleVisibiliteCarnet(c.visibilite), c.contenu]
                              .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "))
                    ForEach(c.commentaires) { Text("« \($0.texte) »").foregroundStyle(.secondary) }
                    if profil == .eleve { GestesEntreeCarnetVue(modele: modele, entree: c) { version += 1 } }
                }
            }
        }
        if profil == .eleve {
            NouvelleEntreeCarnetVue(modele: modele) { version += 1 }
        }
        ParcoursupVue(modele: modele, profil: profil, eleve: eleve)
    }
}

/// Un geste d'écriture : clé d'idempotence par intention, erreurs traduites ; rend le message d'erreur, ou rien si c'est parti.
@MainActor
private func gesteOrientation(_ modele: AppModele, _ intention: String, _ action: @escaping (String) async throws -> Void) async -> String? {
    do {
        _ = try await modele.cles.executer(intention) { (k: String) async throws -> Bool in
            try await action(k)
            return true
        }
        return nil
    } catch {
        switch error {
        case ErreurApi.nonAuthentifie: modele.sessionPerdue(); return ""
        case ErreurApi.appliTropAncienne(let m): modele.miseAJourRequise = m; return ""
        case ErreurApi.horsLigne: return "Pas de réseau : rien n'est parti. Réessaie, rien ne sera enregistré deux fois."
        default: return error.localizedDescription
        }
    }
}

private struct ActivitesOrientationVue: View {
    let modele: AppModele
    let profil: Profil
    let eleve: String
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Section("Activités d'orientation") {
            if let erreur, !erreur.isEmpty { Text(erreur).foregroundStyle(.red) }
            Chargeur(modele: modele, cle: "orientation-activites-\(eleve)-\(version)", charger: {
                do { return direct(try await modele.client!.activitesOrientationEleve(eleve)) }
                catch ErreurApi.interdit { return direct([ActiviteEleveOrientation]()) }
                catch ErreurApi.introuvable { return direct([ActiviteEleveOrientation]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune activité pour le moment.") }
                ForEach(liste) { a in
                    Ligne(titre: a.titre,
                          detail: [dateFr(a.debut), a.lieu, a.description].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "),
                          droite: OrientationSuite.etatInscription(a))
                    if OrientationSuite.inscriptible(a, profil: profil) {
                        Button(a.inscription == nil ? "M'inscrire" : "Me désinscrire") { Task { await basculer(a) } }
                            .buttonStyle(.bordered)
                            .disabled(envoi)
                    }
                }
            }
        }
    }

    @MainActor
    private func basculer(_ a: ActiviteEleveOrientation) async {
        envoi = true
        defer { envoi = false }
        let inscrire = a.inscription == nil
        erreur = await gesteOrientation(modele, "orientation-activite:\(a.id):\(inscrire ? "oui" : "non")") { k in
            try await modele.client!.inscrireActiviteOrientation(eleve, activite: a.id, inscrire: inscrire, cle: k)
        }
        if erreur == nil { version += 1 }
    }
}

/// L'encadrant d'une activité pointe les présences (ORI-126).
private struct EncadrementsOrientationVue: View {
    let modele: AppModele
    @State private var choisie: String?

    var body: some View {
        Section("Activités que j'encadre") {
            Chargeur(modele: modele, cle: "orientation-encadrements", charger: {
                do { return direct(try await modele.client!.mesEncadrementsOrientation()) }
                catch ErreurApi.interdit { return direct([ActiviteEncadree]()) }
                catch ErreurApi.introuvable { return direct([ActiviteEncadree]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune activité à pointer.") }
                ForEach(liste) { a in
                    Ligne(titre: a.titre,
                          detail: [dateFr(a.debut), a.lieu].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "),
                          droite: "\(a.participants) élève(s)")
                    Button(choisie == a.id ? "Fermer" : "Pointer les présences") { choisie = choisie == a.id ? nil : a.id }
                        .buttonStyle(.bordered)
                }
            }
        }
        if let activite = choisie {
            PointageOrientationVue(modele: modele, activite: activite).id(activite)
        }
    }
}

private struct PointageOrientationVue: View {
    let modele: AppModele
    let activite: String
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Section("Présences") {
            if let erreur, !erreur.isEmpty { Text(erreur).foregroundStyle(.red) }
            Chargeur(modele: modele, cle: "orientation-participants-\(activite)-\(version)", charger: {
                do { return direct(try await modele.client!.participantsOrientation(activite)) }
                catch ErreurApi.interdit { return direct([ParticipantOrientation]()) }
                catch ErreurApi.introuvable { return direct([ParticipantOrientation]()) }
            }) { liste, _ in
                ForEach(liste.filter { $0.inscription != "attente" }) { p in
                    VStack(alignment: .leading, spacing: 8) {
                        Ligne(titre: "\(p.nom) \(p.prenom)", droite: OrientationSuite.libellePresence(p.presence))
                        HStack {
                            ForEach(OrientationSuite.presences, id: \.code) { choix in
                                Button(choix.libelle) { Task { await pointer(p, choix.code) } }
                                    .buttonStyle(.bordered)
                                    .disabled(envoi || p.presence == choix.code)
                            }
                        }
                    }
                }
            }
        }
    }

    @MainActor
    private func pointer(_ p: ParticipantOrientation, _ presence: String) async {
        envoi = true
        defer { envoi = false }
        erreur = await gesteOrientation(modele, "orientation-presence:\(activite):\(p.eleveId):\(presence):\(p.presence ?? "")") { k in
            try await modele.client!.pointerOrientation(activite, eleve: p.eleveId, presence: presence, cle: k)
        }
        if erreur == nil { version += 1 }
    }
}

/// Modifier ou supprimer une entrée de son carnet.
private struct GestesEntreeCarnetVue: View {
    let modele: AppModele
    let entree: EntreeCarnetOrientation
    let apres: () -> Void
    @State private var ouvert = false
    @State private var confirmer = false
    @State private var titre = ""
    @State private var contenu = ""
    @State private var visibilite = "privee"
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Button(ouvert ? "Fermer" : "Modifier") {
                titre = entree.titre
                contenu = entree.contenu ?? ""
                visibilite = entree.visibilite
                confirmer = false
                ouvert.toggle()
            }
            .buttonStyle(.bordered)
            if ouvert {
                if let erreur, !erreur.isEmpty { Text(erreur).foregroundStyle(.red) }
                TextField("Titre", text: $titre)
                TextField("Texte", text: $contenu, axis: .vertical).lineLimit(3...10)
                Picker("Visible par", selection: $visibilite) {
                    ForEach(Orientation.visibilitesCarnet, id: \.code) { Text($0.libelle).tag($0.code) }
                }
                HStack {
                    Button("Enregistrer") { Task { await enregistrer() } }
                        .buttonStyle(.borderedProminent)
                        .disabled(envoi || !Orientation.entreeValide(titre: titre, contenu: contenu))
                    Button(confirmer ? "Confirmer la suppression" : "Supprimer", role: .destructive) {
                        if confirmer { Task { await supprimer() } } else { confirmer = true }
                    }
                    .buttonStyle(.bordered)
                    .disabled(envoi)
                }
            }
        }
    }

    @MainActor
    private func enregistrer() async {
        envoi = true
        defer { envoi = false }
        let t = titre.trimmingCharacters(in: .whitespacesAndNewlines)
        let c = contenu.trimmingCharacters(in: .whitespacesAndNewlines)
        let modif = ModifEntreeCarnet(titre: t, contenu: c.isEmpty ? nil : c, visibilite: visibilite, version: entree.version)
        erreur = await gesteOrientation(modele, "carnet-modif:\(entree.id):\(entree.version):\(t):\(c):\(visibilite)") { k in
            try await modele.client!.modifierCarnetOrientation(entree.id, modif, cle: k)
        }
        if erreur == nil { ouvert = false; apres() }
    }

    @MainActor
    private func supprimer() async {
        envoi = true
        defer { envoi = false }
        erreur = await gesteOrientation(modele, "carnet-suppr:\(entree.id)") { k in
            try await modele.client!.supprimerCarnetOrientation(entree.id, cle: k)
        }
        if erreur == nil { apres() }
    }
}

/// Demande de correction de la fiche Avenir par l'élève, et les réponses reçues.
private struct CorrectionFicheVue: View {
    let modele: AppModele
    @State private var version = 0
    @State private var texte = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        if let erreur, !erreur.isEmpty { Text(erreur).foregroundStyle(.red) }
        Chargeur(modele: modele, cle: "orientation-correction-\(version)", charger: {
            do { return direct(try await modele.client!.demandesCorrectionFiche()) }
            catch ErreurApi.interdit { return direct([DemandeCorrectionFiche]()) }
            catch ErreurApi.introuvable { return direct([DemandeCorrectionFiche]()) }
        }) { demandes, _ in
            ForEach(demandes) { Ligne(titre: $0.texte, detail: $0.reponse.map { "Réponse : \($0)" } ?? "En attente de réponse") }
        }
        TextField("Correction demandée", text: $texte, axis: .vertical)
        Button("Demander une correction") { Task { await demander() } }
            .disabled(envoi || texte.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || texte.count > 1000)
    }

    @MainActor
    private func demander() async {
        envoi = true
        defer { envoi = false }
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        erreur = await gesteOrientation(modele, "fiche-correction:\(t)") { k in
            try await modele.client!.demanderCorrectionFiche(NouvelleDemandeCorrection(texte: t), cle: k)
        }
        if erreur == nil { texte = ""; version += 1 }
    }
}

/// Parcoursup : vœux que l'élève choisit de déclarer (facultatif), puis fiche Avenir et avis à partir de la date nationale.
private struct ParcoursupVue: View {
    let modele: AppModele
    let profil: Profil
    let eleve: String
    @State private var version = 0
    @State private var type = "licence"
    @State private var formation = ""
    @State private var etablissement = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Section("Parcoursup") {
            if let erreur, !erreur.isEmpty { Text(erreur).foregroundStyle(.red) }
            Chargeur(modele: modele, cle: "orientation-psup-\(eleve)-\(version)", charger: {
                do { return direct(try await modele.client!.voeuxParcoursup(eleve)) }
                catch ErreurApi.interdit { return direct([VoeuParcoursup]()) }
                catch ErreurApi.introuvable { return direct([VoeuParcoursup]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun vœu déclaré (la déclaration est facultative).") }
                ForEach(liste) { v in
                    Ligne(titre: v.formationLibelle, detail: v.etablissementLibelle ?? "")
                    if profil == .eleve {
                        Button("Retirer", role: .destructive) { Task { await retirer(v.id) } }
                            .buttonStyle(.bordered)
                            .disabled(envoi)
                    }
                }
            }
            Chargeur(modele: modele, cle: "orientation-fiche-\(eleve)", charger: {
                do { return direct(try await modele.client!.ficheAvenir(eleve)?.valeurs ?? []) }
                catch ErreurApi.interdit { return direct([ValeurFicheAvenir]()) }
                catch ErreurApi.introuvable { return direct([ValeurFicheAvenir]()) }
            }) { fiche, _ in
                if !fiche.isEmpty { Text("Fiche Avenir").font(.headline) }
                ForEach(fiche, id: \.libelle) { Ligne(titre: $0.libelle, detail: $0.texte ?? "") }
                if !fiche.isEmpty && profil == .eleve { CorrectionFicheVue(modele: modele) }
            }
            Chargeur(modele: modele, cle: "orientation-avis-\(eleve)", charger: {
                do { return direct(try await modele.client!.avisChefOrientation(eleve)) }
                catch ErreurApi.interdit { return direct([AvisChefOrientation]()) }
                catch ErreurApi.introuvable { return direct([AvisChefOrientation]()) }
            }) { avis, _ in
                ForEach(avis, id: \.formationLibelle) { Ligne(titre: $0.formationLibelle, detail: "Avis du chef d'établissement : \($0.avisLibelle)") }
            }
        }
        if profil == .eleve {
            Section("Déclarer un vœu (facultatif)") {
                Picker("Type", selection: $type) {
                    ForEach(OrientationSuite.typesFormation, id: \.code) { Text($0.libelle).tag($0.code) }
                }
                TextField("Formation", text: $formation)
                TextField("Établissement (facultatif)", text: $etablissement)
                Button("Déclarer ce vœu") { Task { await declarer() } }
                    .disabled(envoi || formation.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || formation.count > 200)
            }
        }
    }

    @MainActor
    private func declarer() async {
        envoi = true
        defer { envoi = false }
        let f = formation.trimmingCharacters(in: .whitespacesAndNewlines)
        let e = etablissement.trimmingCharacters(in: .whitespacesAndNewlines)
        let voeu = NouveauVoeuParcoursup(typeFormation: type, formationLibelle: f, etablissementLibelle: e.isEmpty ? nil : e)
        erreur = await gesteOrientation(modele, "psup-voeu:\(type):\(f):\(e)") { k in
            try await modele.client!.declarerVoeuParcoursup(voeu, cle: k)
        }
        if erreur == nil { formation = ""; etablissement = ""; version += 1 }
    }

    @MainActor
    private func retirer(_ id: String) async {
        envoi = true
        defer { envoi = false }
        erreur = await gesteOrientation(modele, "psup-retrait:\(id)") { k in
            try await modele.client!.retirerVoeuParcoursup(id, cle: k)
        }
        if erreur == nil { version += 1 }
    }
}

/// L'élève écrit dans son carnet : nature, visibilité (préréglée « équipe »), titre, contenu. Clé d'idempotence par saisie.
private struct NouvelleEntreeCarnetVue: View {
    let modele: AppModele
    let apres: () -> Void
    @State private var nature = "reflexion"
    @State private var visibilite = "partagee_equipe"
    @State private var titre = ""
    @State private var contenu = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Section("Ajouter à mon carnet") {
            if let erreur { Text(erreur).foregroundStyle(.red) }
            Picker("Nature", selection: $nature) {
                ForEach(Orientation.naturesCarnet, id: \.code) { Text($0.libelle).tag($0.code) }
            }
            TextField("Titre", text: $titre)
            TextField("Ce que je veux noter (facultatif)", text: $contenu, axis: .vertical).lineLimit(3...10)
            Picker("Visible par", selection: $visibilite) {
                ForEach(Orientation.visibilitesCarnet, id: \.code) { Text($0.libelle).tag($0.code) }
            }
            Button("Ajouter") { Task { await envoyer() } }
                .disabled(envoi || !Orientation.entreeValide(titre: titre, contenu: contenu))
        }
    }

    @MainActor
    private func envoyer() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        let t = titre.trimmingCharacters(in: .whitespacesAndNewlines)
        let c = contenu.trimmingCharacters(in: .whitespacesAndNewlines)
        let entree = NouvelleEntreeCarnet(nature: nature, titre: t, contenu: c.isEmpty ? nil : c, visibilite: visibilite)
        do {
            _ = try await modele.cles.executer("orientation-carnet:\(nature):\(visibilite):\(t):\(c)") { (k: String) async throws -> Bool in
                try await modele.client!.ecrireCarnetOrientation(entree, cle: k)
                return true
            }
            titre = ""; contenu = ""
            apres()
        } catch {
            switch error {
            case ErreurApi.nonAuthentifie: modele.sessionPerdue()
            case ErreurApi.appliTropAncienne(let m): modele.miseAJourRequise = m
            case ErreurApi.horsLigne: erreur = "Pas de réseau : ton entrée n'est pas partie. Réessaie, elle ne sera pas enregistrée deux fois."
            default: erreur = error.localizedDescription
            }
        }
    }
}

/// Confirmer la date proposée, ou la décliner : le refus demande un motif. Clé d'idempotence par rencontre et par réponse.
private struct ReponseRencontre: View {
    let modele: AppModele
    let rencontre: RencontreOrientation
    let apres: () -> Void
    @State private var refus = false
    @State private var motif = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let erreur { Text(erreur).foregroundStyle(.red) }
            HStack {
                Button("Je confirme") { Task { await envoyer(accepte: true) } }
                Button("Cette date ne convient pas") { refus.toggle() }
            }
            .buttonStyle(.bordered)
            .disabled(envoi)
            if refus {
                TextField("Pourquoi (obligatoire)", text: $motif, axis: .vertical)
                Button("Envoyer mon refus") { Task { await envoyer(accepte: false) } }
                    .buttonStyle(.borderedProminent)
                    .disabled(envoi || !Orientation.motifValide(motif))
            }
        }
    }

    @MainActor
    private func envoyer(accepte: Bool) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer("orientation-rencontre:\(rencontre.id):\(accepte ? "oui" : "non")") { (k: String) async throws -> Bool in
                try await modele.client!.repondreRencontreOrientation(rencontre.id, accepte: accepte, motif: accepte ? nil : motif, cle: k)
                return true
            }
            apres()
        } catch {
            switch error {
            case ErreurApi.nonAuthentifie: modele.sessionPerdue()
            case ErreurApi.appliTropAncienne(let m): modele.miseAJourRequise = m
            case ErreurApi.horsLigne: erreur = "Pas de réseau : ta réponse n'est pas partie. Réessaie, elle ne sera pas envoyée deux fois."
            default: erreur = error.localizedDescription
            }
        }
    }
}
#endif
