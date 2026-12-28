#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Jour (fuseau de l'appareil) au format `AAAA-MM-JJ`, décalé de `plusJours`.
private func jourISO(plusJours: Int = 0) -> String {
    let calendrier = Calendar(identifier: .gregorian)
    let f = DateFormatter()
    f.calendar = calendrier
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: calendrier.date(byAdding: .day, value: plusJours, to: Date()) ?? Date())
}

/// Apprentissage (socle 51), lecture seule : l'apprenti suit son contrat, ses visites, ses entretiens et son livret ; le personnel qui
/// suit les apprentis voit les contrats et les alertes. Aucune saisie : tout ce qui écrit reste sur le web (D-003). 403 et 404 sans oracle.
struct EcranApprentissage: View {
    let modele: AppModele
    let profil: Profil

    var body: some View {
        List {
            if profil == .personnel { suivi } else { mesContrats }
        }
        .navigationTitle("Apprentissage")
    }

    @ViewBuilder private var mesContrats: some View {
        SectionMaBourse(modele: modele)
        Section("Mon statut") {
            Chargeur(modele: modele, cle: "apprentissage-mon-statut", charger: {
                do { return direct(try await modele.client!.monStatutApprenant()) }
                catch ErreurApi.interdit { return direct([PeriodeStatutMobile]()) }
                catch ErreurApi.introuvable { return direct([PeriodeStatutMobile]()) }
            }) { periodes, _ in
                if periodes.isEmpty { Text("Aucun statut daté pour le moment.") }
                ForEach(periodes) { p in
                    Ligne(titre: Apprentissage.libelleStatut(p.statut), detail: Apprentissage.libellePeriode(du: dateFr(p.du), au: p.au.map { dateFr($0) }))
                }
            }
        }
        Section("Mon calendrier d'alternance (30 jours)") {
            Chargeur(modele: modele, cle: "apprentissage-calendrier-\(jourISO())", charger: {
                do { return direct(try await modele.client!.monCalendrierAlternance(du: jourISO(), au: jourISO(plusJours: 30))) }
                catch ErreurApi.interdit { return direct([JourAlternance]()) }
                catch ErreurApi.introuvable { return direct([JourAlternance]()) }
            }) { jours, _ in
                if jours.isEmpty { Text("Aucun calendrier publié pour le moment.") }
                ForEach(jours) { j in Ligne(titre: dateFr(j.jour), droite: Apprentissage.libelleLieu(j.lieu)) }
            }
        }
        MesRecapsEmployeur(modele: modele)
        Chargeur(modele: modele, cle: "apprentissage-mes-contrats", charger: {
            do { return direct(try await modele.client!.mesContratsApprentissage()) }
            catch ErreurApi.interdit { return direct([MonContrat]()) }
            catch ErreurApi.introuvable { return direct([MonContrat]()) }
        }) { liste, _ in
            if liste.isEmpty { Text("Aucun contrat d'apprentissage.") }
            ForEach(liste) { c in UnContratApprenti(modele: modele, contrat: c) }
        }
    }

    @ViewBuilder private var suivi: some View {
        Section("Alertes à traiter") {
            Chargeur(modele: modele, cle: "apprentissage-alertes", charger: {
                do { return direct(try await modele.client!.alertesApprentissage()) }
                catch ErreurApi.interdit { return direct([AlerteMobile]()) }
                catch ErreurApi.introuvable { return direct([AlerteMobile]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune alerte ouverte.") }
                ForEach(liste) { a in Ligne(titre: Apprentissage.libelleNature(a.nature), detail: a.description) }
            }
        }
        Section("Apprentis suivis") {
            Chargeur(modele: modele, cle: "apprentissage-suivis", charger: {
                do { return direct(try await modele.client!.contratsSuivis()) }
                catch ErreurApi.interdit { return direct([ContratSuiviMobile]()) }
                catch ErreurApi.introuvable { return direct([ContratSuiviMobile]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun contrat suivi.") }
                ForEach(liste) { c in
                    Ligne(titre: "\(c.prenom) \(c.nom)",
                          detail: "\(c.diplomeCode) — du \(dateFr(c.debut)) au \(dateFr(c.fin))",
                          droite: Apprentissage.libelleEtatContrat(c.etat))
                }
            }
        }
    }
}

/// Ce qui part à l'employeur : l'apprenti le voit avant l'envoi et peut signaler une erreur.
private struct MesRecapsEmployeur: View {
    let modele: AppModele
    @State private var version = 0

    var body: some View {
        Section("Envoyé à mon employeur") {
            Chargeur(modele: modele, cle: "apprentissage-recaps-\(version)", charger: {
                do { return direct(try await modele.client!.mesRecapsEmployeur()) }
                catch ErreurApi.interdit { return direct([RecapEmployeur]()) }
                catch ErreurApi.introuvable { return direct([RecapEmployeur]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun récapitulatif pour le moment.") }
                ForEach(liste) { r in UnRecapEmployeur(modele: modele, recap: r) { version += 1 } }
            }
        }
    }
}

private struct UnRecapEmployeur: View {
    let modele: AppModele
    let recap: RecapEmployeur
    let apres: () -> Void
    @State private var texte = ""
    @State private var message: String?

    var body: some View {
        VStack(alignment: .leading) {
            Ligne(titre: "Semaine du \(dateFr(recap.du))", detail: recap.libelle)
            if recap.lignes.isEmpty { Text("Aucune absence.") }
            ForEach(Array(recap.lignes.enumerated()), id: \.offset) { _, l in
                Ligne(titre: "\(dateFr(l.jour)) \(l.periode == "matin" ? "matin" : "après-midi")",
                      detail: "\(l.minutesManquees) min", droite: l.justifiee ? "Justifiée" : "Non justifiée")
            }
            if recap.valideLe == nil {
                TextField("Signaler une erreur", text: $texte)
                    .onChange(of: texte) { _, t in if t.count > 500 { texte = String(t.prefix(500)) } }
                Text("\(texte.count)/500").font(.caption)
                Button("Envoyer") {
                    Task {
                        do {
                            try await modele.client!.signalerRecapEmployeur(recap.id, texte: texte)
                            message = "Erreur signalée."
                            apres()
                        } catch {
                            message = "Le signalement n'a pas pu être envoyé."
                        }
                    }
                }
                .disabled(texte.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            if let message { Text(message) }
        }
    }
}

private struct UnContratApprenti: View {
    let modele: AppModele
    let contrat: MonContrat

    var body: some View {
        Section(contrat.diplomeCode) {
            Ligne(titre: "Contrat", detail: "du \(dateFr(contrat.debut)) au \(dateFr(contrat.fin))",
                  droite: Apprentissage.libelleEtatContrat(contrat.etat))
        }
        Section("Visites en entreprise") {
            if contrat.visites.isEmpty { Text("Aucune visite prévue.") }
            ForEach(contrat.visites) { v in
                Ligne(titre: dateFr(v.prevueLe), detail: v.lieu, droite: Apprentissage.libelleEtatVisite(v.etat))
            }
        }
        Section("Entretiens tripartites") {
            if contrat.entretiens.isEmpty { Text("Aucun entretien.") }
            ForEach(contrat.entretiens) { e in
                Ligne(titre: dateFr(e.tenuLe), detail: Apprentissage.libelleEntretien(e))
            }
        }
        Section("Mon livret") {
            Chargeur(modele: modele, cle: "apprentissage-livret-\(contrat.id)", charger: {
                do { return direct(try await modele.client!.monLivret(contrat.id)) }
                catch ErreurApi.interdit { return direct([LigneLivretMobile]()) }
                catch ErreurApi.introuvable { return direct([LigneLivretMobile]()) }
            }) { lignes, _ in
                if lignes.isEmpty { Text("Le livret est vide.") }
                ForEach(lignes) { l in
                    Ligne(titre: "\(l.elementLibelle) (\(Apprentissage.libelleRole(l.role)))",
                          detail: "\(dateFr(l.observeLe)) — \(l.appreciation)",
                          droite: Apprentissage.niveau(l.niveau))
                }
            }
        }
    }
}
#endif
