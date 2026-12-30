#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func iso(_ d: Date) -> String {
    var cal = Calendar(identifier: .gregorian)
    cal.timeZone = .current
    let c = cal.dateComponents([.year, .month, .day], from: d)
    return String(format: "%04d-%02d-%02d", c.year ?? 1970, c.month ?? 1, c.day ?? 1)
}

/// Fin de séance du cahier de textes (socle 20, C11), miroir de `FinSeance.kt` : le professeur dit ce qui a été fait en
/// classe et donne le travail, depuis la liste de ses séances du jour. Chaque envoi est confirmé ; une coupure rejoue la même
/// clé (aucun doublon). Rien en cache hors ligne.
struct EcranFinSeance: View {
    let modele: AppModele
    @State private var jour = Date()
    @State private var version = 0

    var body: some View {
        List {
            Section {
                HStack {
                    Button("‹ Veille") { jour = Calendar.current.date(byAdding: .day, value: -1, to: jour) ?? jour }
                    Spacer()
                    Text(FinSeance.jourLisible(iso(jour))).font(Academie.police(.headline))
                    Spacer()
                    Button("Lendemain ›") { jour = Calendar.current.date(byAdding: .day, value: 1, to: jour) ?? jour }
                }
                .buttonStyle(.borderless)
            }
            Chargeur(modele: modele, cle: "fin-seance#\(iso(jour))#\(version)", charger: {
                direct(FinSeance.ordonner(try await modele.client!.seancesCahier(jour: iso(jour))))
            }) { seances, _ in
                let n = FinSeance.aRenseigner(seances)
                if n > 0 { Text("\(n) séance\(n > 1 ? "s" : "") à renseigner.").foregroundStyle(.red) }
                if seances.isEmpty { Text("Aucune séance ce jour-là.") }
                ForEach(seances) { s in
                    if FinSeance.saisissable(s) {
                        NavigationLink { SeanceCahierVue(modele: modele, seance: s) { version += 1 } } label: { ligne(s) }
                    } else {
                        ligne(s)
                    }
                }
            }
        }
        .navigationTitle("Fin de séance")
        .masqueSiCapture()
    }

    private func ligne(_ s: SeanceCahier) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text("\(FinSeance.creneau(s)) · \(FinSeance.titreSeance(s))").font(Academie.police(.headline))
            Text(FinSeance.etat(s)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }
}

private enum Envoi { case contenu, travail }

private struct SeanceCahierVue: View {
    let modele: AppModele
    let seance: SeanceCahier
    let fini: () -> Void
    @State private var contenu: String
    @State private var ressources: String
    @State private var travail = SaisieTravail()
    @State private var tente = false
    @State private var confirmer: Envoi?
    @State private var envoi = false
    @State private var erreur: String?
    @State private var resultat: String?
    @State private var dejaPrevu: String?

    init(modele: AppModele, seance: SeanceCahier, fini: @escaping () -> Void) {
        self.modele = modele; self.seance = seance; self.fini = fini
        _contenu = State(initialValue: seance.contenu?.contenu ?? "")
        _ressources = State(initialValue: seance.contenu?.ressources ?? "")
    }

    private var erreurContenu: String? { FinSeance.erreurContenu(contenu, ressources) }
    private var erreurTravail: String? { FinSeance.erreurTravail(travail, aujourdhui: iso(Date()), jourSeance: seance.jour) }

    var body: some View {
        Form {
            Section { Text("\(FinSeance.jourLisible(seance.jour)) · \(FinSeance.creneau(seance))") }
            if let r = resultat { Section { Text(r).font(Academie.police(.headline)).accessibilityAddTraits(.updatesFrequently) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section("Fait en classe") {
                TextField("Ce qui a été fait", text: $contenu, axis: .vertical).lineLimit(3...10)
                TextField("Ressources (facultatif)", text: $ressources, axis: .vertical).lineLimit(2...6)
                if tente, let e = erreurContenu { Text(e).foregroundStyle(.red) }
                Button("Enregistrer le contenu") {
                    tente = true
                    if erreurContenu == nil { confirmer = .contenu }
                }
                .disabled(envoi || !FinSeance.modifie(seance, contenu, ressources))
            }
            Section("Travail à donner") {
                Picker("Type", selection: $travail.type) {
                    ForEach(FinSeance.types) { Text($0.libelle).tag($0.code) }
                }
                .pickerStyle(.segmented)
                TextField("Titre", text: $travail.titre)
                TextField("Consigne", text: $travail.consigne, axis: .vertical).lineLimit(3...10)
                TextField("Pour le (jj/mm/aaaa)", text: $travail.pourLe).keyboardType(.numbersAndPunctuation)
                    .task(id: travail.pourLe) { await relireCharge() }
                if let d = dejaPrevu { Text(d) }
                TextField("Durée estimée en minutes (facultatif)", text: $travail.duree).keyboardType(.numberPad)
                if tente, let e = erreurTravail { Text(e).foregroundStyle(.red) }
                Button("Donner ce travail") {
                    tente = true
                    if erreurTravail == nil { confirmer = .travail }
                }
                .disabled(envoi)
                Text("Le travail à rendre en ligne, les pièces jointes et les variantes se préparent sur le web.")
                    .font(Academie.police(.footnote)).foregroundStyle(.secondary)
            }
        }
        .navigationTitle(FinSeance.titreSeance(seance))
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .confirmationDialog(
            confirmer == .contenu ? "Enregistrer le contenu ?" : "Donner ce travail ?",
            isPresented: Binding(get: { confirmer != nil }, set: { if !$0 { confirmer = nil } }), titleVisibility: .visible
        ) {
            Button("Envoyer") { if let q = confirmer { Task { await lancer(q) } } }
        } message: {
            Text(confirmer == .contenu
                 ? "Le contenu de la séance sera visible des familles et des élèves dans le cahier de textes."
                 : "« \(FinSeance.net(travail.titre)) » sera visible des familles et des élèves de \(seance.classe.isEmpty ? "la classe" : seance.classe).")
        }
    }

    @MainActor
    /// Ce que la classe a déjà le jour d'échéance saisi (socle 11 MB6, MQ-113).
    private func relireCharge() async {
        dejaPrevu = nil
        guard let classe = seance.classeId, let jour = Formulaires.dateIso(travail.pourLe), let client = modele.client else { return }
        do {
            dejaPrevu = FinSeance.libelleDejaPrevu(try await client.chargeClasse(classeId: classe, jour: jour))
        } catch {
            dejaPrevu = nil
        }
    }

    private func lancer(_ quoi: Envoi) async {
        envoi = true
        erreur = nil
        defer { envoi = false; confirmer = nil }
        do {
            switch quoi {
            case .contenu:
                let c = FinSeance.corpsContenu(contenu, ressources)
                _ = try await modele.cles.executer(FinSeance.intentionContenu(seance.seanceId, c)) { (k: String) async throws -> SeanceContenu in
                    try await modele.client!.renseignerSeance(seance.seanceId, c, cle: k)
                }
                resultat = FinSeance.resultatContenu
            case .travail:
                let c = FinSeance.corpsTravail(seanceId: seance.seanceId, travail)
                let r = try await modele.cles.executer(FinSeance.intentionTravail(c)) { (k: String) async throws -> TravailCree in
                    try await modele.client!.donnerTravail(c, cle: k)
                }
                travail = SaisieTravail()
                tente = false
                resultat = FinSeance.libelleResultatTravail(r) + " " + FinSeance.libelleCharge(r.charge)
            }
            fini()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = FinSeance.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Écran du module (registre).
let ecranFinSeance = EcranDeclare(.finSeance) { EcranFinSeance(modele: $0.modele) }
#endif
