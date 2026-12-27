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
            MesElectionsEtSeances(modele: modele)
            ElusAccordsEtProjets(modele: modele)
        }
            .navigationTitle("Mes instances")
    }
}

private struct MesElectionsEtSeances: View {
    let modele: AppModele

    var body: some View {
        Section("Mes élections") {
            Chargeur(modele: modele, cle: "instances-mes-elections", charger: {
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
                }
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
