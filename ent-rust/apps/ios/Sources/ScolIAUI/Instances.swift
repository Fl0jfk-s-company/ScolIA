#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func aujourdhuiIso() -> String {
    let f = DateFormatter()
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: Date())
}

/// Instances (socle 46), lecture seule : mes mandats, instances de l'année et état de leur composition. Aucune saisie : tout ce qui
/// écrit (instances, mandats, scrutins des délégués) reste sur le web (D-003). 403 et 404 sans oracle.
struct EcranInstances: View {
    let modele: AppModele

    var body: some View {
        List {
            VotesEnSeance(modele: modele)
            MesElectionsEtSeances(modele: modele)
            Section("Mes mandats") {
                Chargeur(modele: modele, cle: "instances-mes-mandats", charger: {
                    do { return direct(try await modele.client!.mesMandatsInstances()) }
                    catch ErreurApi.interdit { return direct([MandatMobile]()) }
                    catch ErreurApi.introuvable { return direct([MandatMobile]()) }
                }) { liste, _ in
                    if liste.isEmpty { Text("Vous ne siégez dans aucune instance en ce moment.") }
                    ForEach(liste) { m in Ligne(titre: m.instanceLibelle, detail: Instances.libelleMandat(m)) }
                }
            }
            Section("Instances de l'année") {
                Chargeur(modele: modele, cle: "instances-annee", charger: {
                    do {
                        guard let annee = try await modele.client!.anneeCouranteInstances() else { return direct([InstanceMobile]()) }
                        return direct(try await modele.client!.instancesDeLAnnee(annee.anneeId))
                    }
                    catch ErreurApi.interdit { return direct([InstanceMobile]()) }
                    catch ErreurApi.introuvable { return direct([InstanceMobile]()) }
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucune instance pour l'année courante.") }
                    ForEach(liste) { i in UneInstance(modele: modele, instance: i) }
                }
            }
        }
        .navigationTitle("Instances")
    }
}

struct EcranMesInstances: View {
    let modele: AppModele

    var body: some View {
        List {
            VotesEnSeance(modele: modele)
            MesElectionsEtSeances(modele: modele)
            RepresentantsParents(modele: modele)
            ElusAccordsEtProjets(modele: modele)
        }
            .navigationTitle("Mes instances")
    }
}

private struct MesElectionsEtSeances: View {
    let modele: AppModele
    @State private var version = 0
    @State private var erreur: String?

    var body: some View {
        Section("Mes élections") {
            if let erreur { Text(erreur) }
            Chargeur(modele: modele, cle: "instances-mes-elections-\(version)", charger: {
                do { return direct(try await modele.client!.mesElections()) }
                catch ErreurApi.interdit { return direct([MonElectionMobile]()) }
                catch ErreurApi.introuvable { return direct([MonElectionMobile]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Vous n'êtes électeur d'aucune élection en cours.") }
                ForEach(liste) { m in
                    Ligne(titre: m.election.libelle, detail: "Scrutin du \(dateFr(m.election.dateScrutin))",
                          droite: Instances.libelleEtatElection(m.election.etat))
                    ForEach(m.listes, id: \.libelle) { l in Text("\(l.libelle) : \(l.candidats.map(\.nom).joined(separator: ", "))") }
                    if !m.elus.isEmpty { Text("Élus : \(m.elus.map(\.nom).joined(separator: ", "))") }
                    if m.accordAttendu == true {
                        Button("J'accepte ma candidature") {
                            Task {
                                do {
                                    try await modele.client!.accepterCandidature(m.election.id)
                                    erreur = nil
                                    version += 1
                                } catch { erreur = "Enregistrement impossible." }
                            }
                        }
                    }
                }
            }
        }
        Section("Délégués de classe") {
            Chargeur(modele: modele, cle: "instances-mes-scrutins-\(version)", charger: {
                do { return direct(try await modele.client!.mesScrutins()) }
                catch ErreurApi.interdit { return direct([MonScrutinMobile]()) }
                catch ErreurApi.introuvable { return direct([MonScrutinMobile]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune élection dans votre classe.") }
                ForEach(liste) { s in
                    Ligne(titre: s.classe, detail: "Scrutin du \(dateFr(s.dateScrutin))", droite: s.candidat ? "Candidat" : "")
                    if s.candidatureOuverte {
                        Button("Je me porte candidat") {
                            Task {
                                do {
                                    try await modele.client!.mePorterCandidat(s.id)
                                    erreur = nil
                                    version += 1
                                } catch { erreur = "Enregistrement impossible." }
                            }
                        }
                    }
                }
            }
        }
        Section("Mes séances") {
            Chargeur(modele: modele, cle: "instances-mes-seances", charger: {
                do { return direct(try await modele.client!.mesSeances()) }
                catch ErreurApi.interdit { return direct([MaSeanceMobile]()) }
                catch ErreurApi.introuvable { return direct([MaSeanceMobile]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune convocation en cours.") }
                ForEach(liste) { d in
                    Ligne(titre: "\(d.seance.instanceLibelle) n° \(d.seance.numero)", detail: "\(dateFr(d.seance.dateSeance)) à \(d.seance.heure)")
                    ForEach(d.points.indices, id: \.self) { i in Text(Instances.libellePoint(d.points[i])) }
                    ForEach(d.pieces ?? []) { p in
                        NavigationLink("Lire : \(p.intitule)") {
                            VisionneuseFichier(modele: modele, nom: p.intitule, mimeType: p.mime ?? "") {
                                try await modele.client!.octetsPieceSeance(p.id)
                            }
                        }
                    }
                    if let texte = d.pvTexte {
                        Text(d.seance.pvEtat == "approuve" ? "Procès-verbal" : "Projet de procès-verbal").font(.headline)
                        Text(texte)
                    }
                }
            }
        }
    }
}

/// Absent tant que le vote sur tablette est éteint ou qu'aucun vote ne me concerne.
private struct VotesEnSeance: View {
    let modele: AppModele
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        Chargeur(modele: modele, cle: "instances-votes-\(version)", charger: {
            do { return direct(try await modele.client!.mesVotesSeance()) }
            catch ErreurApi.interdit { return direct(VoteSeanceMobile()) }
            catch ErreurApi.introuvable { return direct(VoteSeanceMobile()) }
        }) { r, _ in
            if r.actif && !r.scrutins.isEmpty {
                Section("Votes en séance") {
                    if let message { Text(message) }
                    ForEach(r.scrutins) { s in
                        Ligne(titre: s.intitule, detail: "\(s.instanceLibelle) : \(s.votants) voix sur \(s.attendus)\(s.secret ? ", vote secret" : "")")
                        if s.secret { Text(limiteVoteSecret) }
                        if s.mesVoix > 0 {
                            Text("Il vous reste \(s.mesVoix) voix à exprimer.")
                            ForEach(choixVoteSeance, id: \.code) { c in
                                Button(c.libelle) {
                                    Task {
                                        do {
                                            try await modele.client!.voterEnSeance(s.id, choix: c.code)
                                            message = "Voix enregistrée."
                                        } catch { message = "Vote impossible." }
                                        version += 1
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

private struct RepresentantsParents: View {
    let modele: AppModele
    @State private var version = 0
    @State private var message: String?
    @State private var sujet = ""
    @State private var texte = ""
    @State private var reponse = ""

    private func envoyer(_ action: @escaping () async throws -> Void) {
        Task {
            do {
                try await action()
                sujet = ""; texte = ""; reponse = ""
                message = "Envoyé."
                version += 1
            } catch { message = "Envoi impossible." }
        }
    }

    var body: some View {
        Section("Représentants des parents") {
            if let message { Text(message) }
            Chargeur(modele: modele, cle: "instances-representants-\(version)", charger: {
                do { return direct(try await modele.client!.espaceRepresentants()) }
                catch ErreurApi.interdit { return direct(EspaceRepMobile()) }
                catch ErreurApi.introuvable { return direct(EspaceRepMobile()) }
            }) { r, _ in
                ForEach(r.publications) { p in
                    Ligne(titre: p.titre, detail: "\(p.auteur), \(p.destinataire)")
                    Text(p.texte)
                }
                ForEach(r.fils) { f in
                    Ligne(titre: f.sujet, detail: f.destinataire)
                    ForEach(f.messages.indices, id: \.self) { i in
                        Text("\(f.messages[i].deMoi ? "Vous" : f.messages[i].auteur) : \(f.messages[i].texte)")
                    }
                    if !reponse.isEmpty {
                        Button("Envoyer ma réponse ici") { envoyer { try await modele.client!.repondreAuFil(f.id, texte: reponse) } }
                    }
                }
                if !r.fils.isEmpty { TextField("Ma réponse", text: $reponse) }
                if !r.destinations.isEmpty {
                    TextField("Sujet", text: $sujet)
                    TextField("Message", text: $texte)
                    ForEach(r.destinations.indices, id: \.self) { i in
                        let d = r.destinations[i]
                        Button("Écrire à : \(d.libelle)") {
                            envoyer { try await modele.client!.ecrireAuxRepresentants(classeId: d.classeId, sujet: sujet, texte: texte) }
                        }
                        .disabled(sujet.isEmpty || texte.isEmpty)
                    }
                }
                if r.destinations.isEmpty && r.fils.isEmpty && r.publications.isEmpty { Text("Aucun représentant à joindre pour le moment.") }
            }
        }
    }
}

private struct ElusAccordsEtProjets: View {
    let modele: AppModele
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        Section("Mes projets (CVL, CVC)") {
            Chargeur(modele: modele, cle: "instances-mes-projets", charger: {
                do { return direct(try await modele.client!.mesProjetsEleves()) }
                catch ErreurApi.interdit { return direct(MesProjetsMobile(projets: [])) }
                catch ErreurApi.introuvable { return direct(MesProjetsMobile(projets: [])) }
            }) { r, _ in
                if r.projets.isEmpty { Text("Aucun projet. Un élu au CVL ou au CVC dépose un projet depuis le web.") }
                ForEach(r.projets) { p in
                    Ligne(titre: p.titre, detail: p.reponse.map { "Réponse : \($0)" } ?? p.instanceLibelle)
                }
            }
        }
        Section("Mes accords") {
            if let message { Text(message) }
            Chargeur(modele: modele, cle: "instances-mes-accords-\(version)", charger: {
                do { return direct(try await modele.client!.mesAccordsAssociations()) }
                catch ErreurApi.interdit { return direct(MesAccordsMobile(concerne: false, accords: [])) }
                catch ErreurApi.introuvable { return direct(MesAccordsMobile(concerne: false, accords: [])) }
            }) { r, _ in
                if !r.concerne { Text("Les accords concernent les responsables d'élèves.") }
                if !r.accords.isEmpty { Text("Avec votre accord, votre nom, votre adresse postale et votre courriel figurent sur la liste remise à l'association. Vous pouvez le retirer à tout moment ; une liste déjà remise n'est pas reprise.") }
                ForEach(r.accords, id: \.associationId) { x in
                    Ligne(titre: x.nom, detail: x.accorde ? "Accord donné" : "Pas d'accord")
                    Button(x.accorde ? "Retirer mon accord" : "Donner mon accord") {
                        Task {
                            do {
                                try await modele.client!.poserAccordAssociation(x.associationId, accorde: !x.accorde)
                                message = nil
                                version += 1
                            } catch { message = "Enregistrement impossible." }
                        }
                    }
                }
            }
        }
        Section("Annuaire des élus") {
            Chargeur(modele: modele, cle: "instances-annuaire", charger: {
                do { return direct(try await modele.client!.annuaireElus()) }
                catch ErreurApi.interdit { return direct(AnnuaireElusMobile(elus: [], associations: [])) }
                catch ErreurApi.introuvable { return direct(AnnuaireElusMobile(elus: [], associations: [])) }
            }) { r, _ in
                if r.elus.isEmpty { Text("Aucun élu en cours de mandat.") }
                ForEach(r.elus.indices, id: \.self) { i in
                    let e = r.elus[i]
                    Ligne(titre: e.nom, detail: [e.instanceLibelle, e.collegeLibelle, e.classe].compactMap { $0 }.joined(separator: ", "))
                }
                ForEach(r.associations.indices, id: \.self) { i in
                    Ligne(titre: r.associations[i].nom, detail: r.associations[i].contactPublic ?? "Association de parents")
                }
            }
        }
    }
}

private struct UneInstance: View {
    let modele: AppModele
    let instance: InstanceMobile

    var body: some View {
        Chargeur(modele: modele, cle: "instances-composition-\(instance.id)", charger: {
            do { return direct(Optional(try await modele.client!.compositionInstance(instance.id, date: aujourdhuiIso()))) }
            catch ErreurApi.interdit { return direct(nil as CompositionMobile?) }
            catch ErreurApi.introuvable { return direct(nil as CompositionMobile?) }
        }) { composition, _ in
            Ligne(titre: instance.libelle, detail: "depuis le \(dateFr(instance.du))",
                  droite: composition.map { Instances.libelleComposition($0) })
        }
    }
}
#endif
