package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.AjouterConvoqueBody
import fr.scolia.mobile.core.AnnulerReunionBody
import fr.scolia.mobile.core.AccompagnementVue
import fr.scolia.mobile.core.DefinirPlagesBody
import fr.scolia.mobile.core.DemanderBilansBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.EleveLigne
import fr.scolia.mobile.core.Inclusion
import fr.scolia.mobile.core.InclusionAesh
import fr.scolia.mobile.core.InclusionIn10b
import fr.scolia.mobile.core.InclusionMesures
import fr.scolia.mobile.core.InclusionReunions
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MaConvocation
import fr.scolia.mobile.core.NouveauBilanBody
import fr.scolia.mobile.core.NouveauCompteRenduBody
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.ReunionVue
import fr.scolia.mobile.core.SignalerNonApplicationBody
import fr.scolia.mobile.core.TerminerAccompagnementBody
import fr.scolia.mobile.core.TraiterSignalementBody
import fr.scolia.mobile.core.accompagnements
import fr.scolia.mobile.core.affecterAccompagnant
import fr.scolia.mobile.core.ajouterCompteRendu
import fr.scolia.mobile.core.annuaire
import fr.scolia.mobile.core.annulerReunion
import fr.scolia.mobile.core.bilansReunion
import fr.scolia.mobile.core.comptesRendus
import fr.scolia.mobile.core.convoquer
import fr.scolia.mobile.core.deconvoquer
import fr.scolia.mobile.core.definirPlages
import fr.scolia.mobile.core.demanderBilans
import fr.scolia.mobile.core.diffuserReleve
import fr.scolia.mobile.core.listerEleves
import fr.scolia.mobile.core.mesAccompagnes
import fr.scolia.mobile.core.mesBilansARediger
import fr.scolia.mobile.core.mesConvocations
import fr.scolia.mobile.core.mesElevesAmenages
import fr.scolia.mobile.core.mesMesures
import fr.scolia.mobile.core.mesSignalementsMesures
import fr.scolia.mobile.core.mesuresNonLues
import fr.scolia.mobile.core.noterAccompagnement
import fr.scolia.mobile.core.noterApplication
import fr.scolia.mobile.core.notesAccompagnement
import fr.scolia.mobile.core.planifierReunion
import fr.scolia.mobile.core.reporterReunion
import fr.scolia.mobile.core.reunionsEleve
import fr.scolia.mobile.core.saisirBilan
import fr.scolia.mobile.core.signalementsMesures
import fr.scolia.mobile.core.signalerNonApplication
import fr.scolia.mobile.core.syntheseAccompagnements
import fr.scolia.mobile.core.syntheseApplication
import fr.scolia.mobile.core.tenirReunion
import fr.scolia.mobile.core.terminerAccompagnement
import fr.scolia.mobile.core.traiterSignalement
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

// Inclusion : mesures en classe (IN3b), accompagnement AESH (IN4a), réunions et bilans (IN5a, IN5b). Santé indirecte : lecture à chaque
// ouverture auprès du serveur (jamais le cache hors ligne), aucun rafraîchissement automatique. Le client n'affiche que ce que le serveur
// renvoie : un refus (403) ou un « introuvable » masque la section sans en dire plus. Écritures avec clé d'intention, confirmation avant
// les gestes sensibles.

val ecranInclusionMesures = EcranDeclare(InclusionMesures.MODULE) { m, c, _ -> EcranInclusionMesures(m, c) }
val ecranInclusionAesh = EcranDeclare(InclusionAesh.MODULE) { m, _, _ -> EcranInclusionAesh(m) }
val ecranInclusionReunions = EcranDeclare(InclusionReunions.MODULE) { m, _, _ -> EcranInclusionReunions(m) }

// ---------- Outils communs ----------

private fun <T> direct(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Lecture dont un refus ou un « introuvable » donne `null` : la section n'est alors pas affichée (aucune explication au client). */
private suspend fun <T : Any> ouNull(lire: suspend () -> T): T? = try {
    lire()
} catch (e: ErreurApi.Interdit) {
    null
} catch (e: ErreurApi.Introuvable) {
    null
}

/** État d'un geste d'écriture : envoi en cours, erreur et message de réussite. */
private class Gestes(private val modele: AppModele, private val portee: CoroutineScope) {
    var envoi by mutableStateOf(false)
    var erreur by mutableStateOf<String?>(null)
    var message by mutableStateOf<String?>(null)

    fun agir(ok: String, apres: () -> Unit = {}, action: suspend () -> Unit) {
        envoi = true
        portee.launch {
            erreur = null
            try {
                action()
                if (ok.isNotEmpty()) message = ok
                apres()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: ErreurApi.Interdit) {
                erreur = "Cette action n'est pas disponible pour vous."
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "L'opération n'a pas abouti."
            } finally {
                envoi = false
            }
        }
    }
}

@Composable
private fun rememberGestes(modele: AppModele): Gestes {
    val portee = rememberCoroutineScope()
    return remember(modele) { Gestes(modele, portee) }
}

@Composable
private fun Rubrique(texte: String) {
    Text(texte, Modifier.semantics { heading() }.padding(top = 8.dp), style = MaterialTheme.typography.titleMedium)
}

@Composable
private fun Retour(g: Gestes) {
    g.message?.let { Text(it, Modifier.testTag("inclusion-message")) }
    MessageErreur(g.erreur)
}

/** Boutons radio (cible tactile 48 dp) : `options` = (code, libellé). */
@Composable
private fun Choix(options: List<Pair<String, String>>, choisi: String?, surChoix: (String) -> Unit) {
    options.forEach { (code, libelle) ->
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(choisi == code, role = Role.RadioButton) { surChoix(code) },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            RadioButton(selected = choisi == code, onClick = null)
            Text(libelle, Modifier.padding(start = 8.dp))
        }
    }
}

@Composable
private fun Bouton(texte: String, desc: String? = null, actif: Boolean = true, onClick: () -> Unit) {
    OutlinedButton(
        onClick = onClick,
        enabled = actif,
        modifier = Modifier.heightIn(min = 48.dp).let { if (desc != null) it.semantics { contentDescription = desc } else it },
    ) { Text(texte) }
}

/** Fenêtre de confirmation : rien ne part avant « confirmer ». */
@Composable
private fun Dialogue(titre: String, g: Gestes, ok: String, surOk: () -> Unit, fermer: () -> Unit, contenu: @Composable () -> Unit) {
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!g.envoi) fermer() },
        title = { Text(titre) },
        text = { Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) { contenu(); MessageErreur(g.erreur) } },
        confirmButton = { TextButton(enabled = !g.envoi, onClick = surOk, modifier = Modifier.heightIn(min = 48.dp)) { Text(ok) } },
        dismissButton = { TextButton(enabled = !g.envoi, onClick = fermer, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour") } },
    )
}

/** Recherche d'un élève (portée jugée par le serveur) ; `surChoix` reçoit la ligne choisie. */
@Composable
private fun ChoixEleve(modele: AppModele, choisi: EleveLigne?, surChoix: (EleveLigne?) -> Unit) {
    var q by remember { mutableStateOf("") }
    var trouves by remember { mutableStateOf<List<EleveLigne>?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    if (choisi != null) {
        Ligne("Élève : ${choisi.prenom} ${choisi.nom}", choisi.classe)
        Bouton("Changer d'élève") { surChoix(null); trouves = null }
        return
    }
    OutlinedTextField(q, { q = it }, label = { Text("Nom de l'élève") }, modifier = Modifier.fillMaxWidth())
    Bouton("Chercher un élève", actif = q.trim().length >= 2) {
        portee.launch {
            erreur = null
            try {
                trouves = modele.client!!.listerEleves(q).eleves
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                trouves = null
                erreur = InclusionMesures.INDISPONIBLE
            }
        }
    }
    MessageErreur(erreur)
    trouves?.let { l ->
        if (l.isEmpty()) Text("Aucun élève trouvé.")
        l.forEach { e -> TextButton(onClick = { surChoix(e) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("${e.prenom} ${e.nom}" + (e.classe?.let { " ($it)" } ?: "")) } }
    }
}

/** Recherche dans l'annuaire du personnel ; `surChoix` reçoit (agent_id, nom). */
@Composable
private fun ChoixAgent(modele: AppModele, choisi: String?, surChoix: (String?, String?) -> Unit) {
    var q by remember { mutableStateOf("") }
    var trouves by remember { mutableStateOf<List<Pair<String, String>>?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    if (choisi != null) {
        Ligne("Personne : $choisi", null)
        Bouton("Changer de personne") { surChoix(null, null); trouves = null }
        return
    }
    OutlinedTextField(q, { q = it }, label = { Text("Nom ou fonction") }, modifier = Modifier.fillMaxWidth())
    Bouton("Chercher dans l'annuaire", actif = q.trim().length >= 2) {
        portee.launch {
            erreur = null
            try {
                trouves = modele.client!!.annuaire(q.trim()).map { it.agentId to it.nomAffiche }
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                trouves = null
                erreur = InclusionAesh.INDISPONIBLE
            }
        }
    }
    MessageErreur(erreur)
    trouves?.let { l ->
        if (l.isEmpty()) Text("Personne trouvée : aucune.")
        l.forEach { (id, nom) -> TextButton(onClick = { surChoix(id, nom) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text(nom) } }
    }
}

// =====================================================================================================================
// IN3b : mesures en classe
// =====================================================================================================================

@Composable
fun EcranInclusionMesures(modele: AppModele, c: EtatConnexion.Connecte) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mesures en classe")
        when (c.espace.profil) {
            Profil.PERSONNEL -> MesuresPersonnel(modele)
            Profil.ELEVE -> c.me.eleveId?.let { MesuresFamille(modele, it) } ?: Text("Compte élève non lié.")
            else -> AvecEnfants(modele) { e -> MesuresFamille(modele, e.id) }
        }
    }
}

@Composable
private fun MesuresFamille(modele: AppModele, eleveId: String) {
    val g = rememberGestes(modele)
    var aSignaler by remember(eleveId) { mutableStateOf<fr.scolia.mobile.core.MaMesure?>(null) }
    Chargeur("inclusion-mes-mesures-$eleveId", modele::sessionPerdue, {
        direct(ouNull { modele.client!!.mesMesures(eleveId) } to ouNull { modele.client!!.mesSignalementsMesures() })
    }) { (mesures, signalements), recharger ->
        Retour(g)
        Rubrique("Mesures en vigueur")
        if (mesures == null) Text(InclusionMesures.INDISPONIBLE)
        else if (mesures.isEmpty()) Text("Aucune mesure en vigueur.")
        mesures?.forEach { m ->
            Column(Modifier.padding(vertical = 4.dp)) {
                Text(m.libelle, style = MaterialTheme.typography.titleSmall)
                if (m.explication.isNotBlank()) Text(m.explication, style = MaterialTheme.typography.bodySmall)
                Bouton("Signaler qu'elle n'est pas appliquée", desc = "Signaler que la mesure ${m.libelle} n'est pas appliquée") { g.erreur = null; g.message = null; aSignaler = m }
            }
            HorizontalDivider()
        }
        Rubrique("Mes signalements")
        if (signalements.isNullOrEmpty()) Text("Aucun signalement.")
        signalements?.forEach { s ->
            Ligne(if (s.prenom.isEmpty()) s.libelle else "${s.prenom} — ${s.libelle}", "Signalé le ${dateFr(s.signaleLe)}", droite = if (s.traiteLe != null) "Traité" else "En attente")
            Text(InclusionMesures.libelleReponse(s.reponse), style = MaterialTheme.typography.bodySmall)
        }
        aSignaler?.let { m ->
            Dialogue(
                "Signaler cette mesure ?", g, "Envoyer le signalement",
                surOk = {
                    val corps = SignalerNonApplicationBody(eleveId, m.code)
                    g.agir(InclusionMesures.SIGNALE, apres = { aSignaler = null; recharger() }) {
                        modele.cles.executer(InclusionMesures.intentionSignalement(corps)) { k -> modele.client!!.signalerNonApplication(corps, k) }
                    }
                },
                fermer = { aSignaler = null },
            ) {
                Text(m.libelle, style = MaterialTheme.typography.titleSmall)
                Text("L'équipe sera prévenue que cette mesure n'est pas appliquée en classe. Elle vous répondra ici.", style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

@Composable
private fun MesuresPersonnel(modele: AppModele) {
    val g = rememberGestes(modele)
    var impossible by remember { mutableStateOf<Triple<String, String, String>?>(null) } // élève, code, libellé
    var motif by remember { mutableStateOf<String?>(null) }
    var aTraiter by remember { mutableStateOf<fr.scolia.mobile.core.SignalementVue?>(null) }
    var reponse by remember { mutableStateOf<String?>(null) }
    Chargeur("inclusion-mesures-personnel", modele::sessionPerdue, {
        val eleves = ouNull { modele.client!!.mesElevesAmenages() }
        val signalements = ouNull { modele.client!!.signalementsMesures() }
        val nonLues = ouNull { modele.client!!.mesuresNonLues() }
        val synthese = ouNull { modele.client!!.syntheseApplication() }
        direct(arrayOf<Any?>(eleves, signalements, nonLues, synthese))
    }) { lu, recharger ->
        @Suppress("UNCHECKED_CAST") val eleves = lu[0] as List<fr.scolia.mobile.core.EleveAmenage>?
        @Suppress("UNCHECKED_CAST") val signalements = lu[1] as List<fr.scolia.mobile.core.SignalementVue>?
        @Suppress("UNCHECKED_CAST") val nonLues = lu[2] as List<fr.scolia.mobile.core.VersionSansLecture>?
        @Suppress("UNCHECKED_CAST") val synthese = lu[3] as List<fr.scolia.mobile.core.SyntheseApplication>?
        Retour(g)
        Rubrique("Mesures de mes élèves")
        if (eleves == null) Text(InclusionMesures.INDISPONIBLE)
        else if (eleves.isEmpty()) Text("Aucun élève à aménagement.")
        eleves?.forEach { e ->
            Text(InclusionIn10b.nomComplet(e) + (e.classe?.let { " ($it)" } ?: ""), style = MaterialTheme.typography.titleSmall)
            e.mesures.forEach { m ->
                Text(m.libelle)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Bouton("Appliquée", desc = "Mesure ${m.libelle} appliquée pour ${e.prenom} ${e.nom}", actif = !g.envoi) {
                        g.message = null
                        val corps = InclusionMesures.corpsApplication(e.eleveId, m.code, true, null)
                        g.agir(InclusionMesures.APPLICATION_NOTEE) {
                            modele.cles.executer(InclusionMesures.intentionApplication(corps)) { k -> modele.client!!.noterApplication(corps, k) }
                        }
                    }
                    Bouton("Pas pu l'appliquer", desc = "Mesure ${m.libelle} impossible à appliquer pour ${e.prenom} ${e.nom}", actif = !g.envoi) {
                        g.message = null; g.erreur = null; motif = null; impossible = Triple(e.eleveId, m.code, m.libelle)
                    }
                }
            }
            HorizontalDivider()
        }
        if (nonLues != null && nonLues.isNotEmpty()) {
            Rubrique("Mesures pas encore lues")
            nonLues.forEach { v ->
                Ligne(
                    "${v.prenom} ${v.nom}",
                    "En vigueur depuis le ${dateFr(v.enVigueurDu)} (${v.jours} jours)",
                    droite = if (v.aRelancer) "À relancer" else null,
                )
            }
        }
        if (signalements != null) {
            Rubrique("Signalements à traiter")
            if (signalements.isEmpty()) Text("Aucun signalement en attente.")
            signalements.forEach { s ->
                Ligne("${s.prenom} ${s.nom} — ${s.libelle}", "Signalé le ${dateFr(s.signaleLe)} (${InclusionMesures.libelleOrigine(s.origine)})")
                Bouton("Répondre", desc = "Répondre au signalement de ${s.prenom} ${s.nom} sur ${s.libelle}") { g.erreur = null; g.message = null; reponse = null; aTraiter = s }
            }
        }
        if (synthese != null && synthese.isNotEmpty()) {
            Rubrique("Application des mesures")
            synthese.forEach { s -> Ligne("${s.prenom} ${s.nom} — ${s.libelle}", InclusionMesures.tauxApplication(s)) }
        }
        impossible?.let { (eleve, code, libelle) ->
            Dialogue(
                "Mesure impossible à appliquer", g, "Enregistrer",
                surOk = {
                    val err = InclusionMesures.erreurApplication(false, motif)
                    if (err != null) g.erreur = err else {
                        val corps = InclusionMesures.corpsApplication(eleve, code, false, motif)
                        g.agir(InclusionMesures.APPLICATION_NOTEE, apres = { impossible = null; recharger() }) {
                            modele.cles.executer(InclusionMesures.intentionApplication(corps)) { k -> modele.client!!.noterApplication(corps, k) }
                        }
                    }
                },
                fermer = { impossible = null },
            ) {
                Text(libelle, style = MaterialTheme.typography.titleSmall)
                Text("Pourquoi n'a-t-elle pas pu être appliquée ?")
                Choix(InclusionMesures.MOTIFS.map { it to InclusionMesures.libelleMotif(it) }, motif) { motif = it; g.erreur = null }
            }
        }
        aTraiter?.let { s ->
            Dialogue(
                "Répondre au signalement", g, "Envoyer la réponse",
                surOk = {
                    val r = reponse
                    if (r == null) g.erreur = "Choisissez la réponse." else {
                        g.agir(InclusionMesures.TRAITE, apres = { aTraiter = null; recharger() }) {
                            modele.cles.executer(InclusionMesures.intentionReponse(s.id, r)) { k -> modele.client!!.traiterSignalement(s.id, TraiterSignalementBody(r), k) }
                        }
                    }
                },
                fermer = { aTraiter = null },
            ) {
                Text("${s.prenom} ${s.nom} — ${s.libelle}", style = MaterialTheme.typography.titleSmall)
                Text("La famille ou l'élève verra cette réponse.", style = MaterialTheme.typography.bodySmall)
                Choix(InclusionMesures.REPONSES.map { it to InclusionMesures.libelleReponse(it) }, reponse) { reponse = it; g.erreur = null }
            }
        }
    }
}

// =====================================================================================================================
// IN4a : AESH
// =====================================================================================================================

@Composable
fun EcranInclusionAesh(modele: AppModele) {
    val g = rememberGestes(modele)
    var eleveAffectation by remember { mutableStateOf<EleveLigne?>(null) }
    var agent by remember { mutableStateOf<Pair<String, String>?>(null) }
    var type by remember { mutableStateOf<String?>(null) }
    var minutes by remember { mutableStateOf("") }
    var du by remember { mutableStateOf("") }
    var temporaire by remember { mutableStateOf(false) }
    var confirmerAffectation by remember { mutableStateOf(false) }
    var plagesDe by remember { mutableStateOf<AccompagnementVue?>(null) }
    var finDe by remember { mutableStateOf<AccompagnementVue?>(null) }
    var motifFin by remember { mutableStateOf<String?>(null) }
    var notesDe by remember { mutableStateOf<fr.scolia.mobile.core.MonAccompagne?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Accompagnement AESH")
        Chargeur("inclusion-aesh", modele::sessionPerdue, {
            direct(arrayOf<Any?>(
                ouNull { modele.client!!.mesAccompagnes() },
                ouNull { modele.client!!.accompagnements() },
                ouNull { modele.client!!.syntheseAccompagnements() },
            ))
        }) { lu, recharger ->
            @Suppress("UNCHECKED_CAST") val mes = lu[0] as List<fr.scolia.mobile.core.MonAccompagne>?
            @Suppress("UNCHECKED_CAST") val gestion = lu[1] as List<AccompagnementVue>?
            @Suppress("UNCHECKED_CAST") val synthese = lu[2] as List<fr.scolia.mobile.core.SyntheseAccompagnement>?
            Retour(g)
            if (!mes.isNullOrEmpty()) {
                Rubrique("Mes accompagnés")
                mes.forEach { a ->
                    Ligne("${a.prenom} ${a.nom}", Inclusion.libelleType(a.typeAccompagnement))
                    a.plages.forEach { Text("• ${Inclusion.libellePlage(it)}", style = MaterialTheme.typography.bodySmall) }
                    if (a.mesures.isNotEmpty()) Text("Mesures : " + a.mesures.joinToString(", ") { it.libelle }, style = MaterialTheme.typography.bodySmall)
                    Bouton("Notes", desc = "Notes d'accompagnement de ${a.prenom} ${a.nom}") { g.erreur = null; g.message = null; notesDe = a }
                    HorizontalDivider()
                }
            }
            if (gestion != null) {
                Rubrique("Accompagnements en cours")
                if (gestion.isEmpty()) Text("Aucun accompagnement en cours.")
                gestion.forEach { a ->
                    Card(Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text("${a.prenom} ${a.nom}", style = MaterialTheme.typography.titleSmall)
                            Text("${Inclusion.libelleType(a.typeAccompagnement)} — ${a.agentNom}" + if (a.temporaire) " (temporaire)" else "")
                            Text(InclusionAesh.periode(a), style = MaterialTheme.typography.bodySmall)
                            Text(InclusionAesh.resume(a.minutesPlanifiees, a.minutesNotifiees.toLong()), style = MaterialTheme.typography.bodySmall)
                            a.plages.forEach { Text("• ${InclusionAesh.libelleNaturePlage(it.nature)} : ${Inclusion.libellePlage(it)}", style = MaterialTheme.typography.bodySmall) }
                            if (InclusionAesh.enCours(a)) {
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Bouton("Plages", desc = "Modifier les plages de ${a.prenom} ${a.nom}") { g.erreur = null; g.message = null; plagesDe = a }
                                    Bouton("Terminer", desc = "Terminer l'accompagnement de ${a.prenom} ${a.nom}") { g.erreur = null; g.message = null; motifFin = null; finDe = a }
                                }
                            } else a.motifFin?.let { Text("Terminé : ${InclusionAesh.libelleMotifFin(it)}", style = MaterialTheme.typography.bodySmall) }
                        }
                    }
                }
                Rubrique("Affecter un accompagnant")
                ChoixEleve(modele, eleveAffectation) { eleveAffectation = it }
                ChoixAgent(modele, agent?.second) { id, nom -> agent = if (id != null && nom != null) id to nom else null }
                Text("Type d'accompagnement")
                Choix(InclusionAesh.TYPES.map { it to Inclusion.libelleType(it) }, type) { type = it }
                OutlinedTextField(minutes, { minutes = it.filter { c -> c.isDigit() }.take(4) }, label = { Text("Minutes notifiées par semaine") }, modifier = Modifier.fillMaxWidth())
                OutlinedTextField(du, { du = it.take(10) }, label = { Text("Début (AAAA-MM-JJ, facultatif)") }, modifier = Modifier.fillMaxWidth())
                Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(checked = temporaire, onCheckedChange = { temporaire = it })
                    Text("Affectation temporaire", Modifier.padding(start = 8.dp))
                }
                Button(
                    enabled = !g.envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                    onClick = {
                        val err = if (eleveAffectation == null) "Choisissez l'élève." else InclusionAesh.erreurAffectation(agent?.first, type, minutes, du)
                        g.message = null
                        g.erreur = err
                        if (err == null) confirmerAffectation = true
                    },
                ) { Text("Affecter") }
                if (confirmerAffectation) {
                    val e = eleveAffectation!!
                    val corps = InclusionAesh.corpsAffectation(e.id, agent!!.first, type!!, minutes, du, temporaire)
                    Dialogue(
                        "Confirmer l'affectation ?", g, "Affecter",
                        surOk = {
                            g.agir(InclusionAesh.AFFECTE, apres = {
                                confirmerAffectation = false; eleveAffectation = null; agent = null; type = null; minutes = ""; du = ""; temporaire = false; recharger()
                            }) {
                                modele.cles.executer(InclusionAesh.intentionAffectation(corps)) { k -> modele.client!!.affecterAccompagnant(corps, k) }
                            }
                        },
                        fermer = { confirmerAffectation = false },
                    ) {
                        Text("${e.prenom} ${e.nom} sera accompagné par ${agent!!.second}.")
                        Text("${Inclusion.libelleType(type!!)}, ${InclusionAesh.duree(corps.minutesNotifiees.toLong())} par semaine.", style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
            if (!synthese.isNullOrEmpty()) {
                Rubrique("Synthèse des heures")
                synthese.forEach { s -> Ligne("${s.prenom} ${s.nom}", InclusionAesh.resume(s.minutesPlanifiees, s.minutesNotifiees)) }
            }
            if (mes == null && gestion == null && synthese == null) Text(InclusionAesh.INDISPONIBLE)

            // Des plages en conflit sont enregistrées quand même : fermer relit la liste, sinon une reprise renverrait les anciennes.
            plagesDe?.let { a -> DialoguePlages(modele, g, a, fermer = { plagesDe = null; recharger() }, apres = { plagesDe = null; recharger() }) }
            finDe?.let { a ->
                Dialogue(
                    "Terminer l'accompagnement ?", g, "Terminer",
                    surOk = {
                        val m = motifFin
                        val err = InclusionAesh.erreurFin(m)
                        if (err != null) g.erreur = err else {
                            val corps = TerminerAccompagnementBody(m!!)
                            g.agir(InclusionAesh.TERMINE, apres = { finDe = null; recharger() }) {
                                modele.cles.executer(InclusionAesh.intentionFin(a.id, corps)) { k -> modele.client!!.terminerAccompagnement(a.id, corps, k) }
                            }
                        }
                    },
                    fermer = { finDe = null },
                ) {
                    Text("${a.prenom} ${a.nom} — ${a.agentNom}", style = MaterialTheme.typography.titleSmall)
                    Text("L'accès de l'accompagnant aux informations de l'élève prend fin aujourd'hui.", style = MaterialTheme.typography.bodySmall)
                    Choix(InclusionAesh.MOTIFS_FIN.map { it to InclusionAesh.libelleMotifFin(it) }, motifFin) { motifFin = it; g.erreur = null }
                }
            }
            notesDe?.let { a -> DialogueNotes(modele, g, a) { notesDe = null } }
        }
    }
}

/** Plages hebdomadaires : le serveur remplace l'ensemble ; les chevauchements avec un autre élève reviennent en « conflits ». */
@Composable
private fun DialoguePlages(modele: AppModele, g: Gestes, a: AccompagnementVue, fermer: () -> Unit, apres: () -> Unit) {
    var plages by remember(a.id) { mutableStateOf(a.plages) }
    var jour by remember { mutableStateOf<Int?>(null) }
    var debut by remember { mutableStateOf("") }
    var fin by remember { mutableStateOf("") }
    var nature by remember { mutableStateOf("cours") }
    var conflits by remember { mutableStateOf<List<String>>(emptyList()) }
    Dialogue(
        "Plages de ${a.prenom} ${a.nom}", g, "Enregistrer les plages",
        surOk = {
            val corps = DefinirPlagesBody(plages)
            g.agir(InclusionAesh.PLAGES_ENREGISTREES, apres = {}) {
                val r = modele.cles.executer(InclusionAesh.intentionPlages(a.id, corps)) { k -> modele.client!!.definirPlages(a.id, corps, k) }
                conflits = r.conflits.map { InclusionAesh.libelleConflit(it) }
                if (conflits.isEmpty()) apres()
            }
        },
        fermer = fermer,
    ) {
        if (plages.isEmpty()) Text("Aucune plage.")
        plages.forEachIndexed { i, p ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("${InclusionAesh.libelleNaturePlage(p.nature)} : ${Inclusion.libellePlage(p)}", Modifier.weight(1f))
                TextButton(onClick = { plages = plages.filterIndexed { j, _ -> j != i }; conflits = emptyList() }, modifier = Modifier.heightIn(min = 48.dp).semantics { contentDescription = "Retirer la plage ${Inclusion.libellePlage(p)}" }) { Text("Retirer") }
            }
        }
        if (conflits.isNotEmpty()) {
            Text("Plages enregistrées, mais en conflit :", style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.error)
            conflits.forEach { Text("• $it") }
        }
        HorizontalDivider()
        Text("Ajouter une plage", style = MaterialTheme.typography.titleSmall)
        Choix((1..7).map { it.toString() to Inclusion.libelleJour(it).replaceFirstChar { c -> c.uppercase() } }, jour?.toString()) { jour = it.toInt() }
        OutlinedTextField(debut, { debut = it.take(8) }, label = { Text("Début (8 h 30)") }, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(fin, { fin = it.take(8) }, label = { Text("Fin (10 h)") }, modifier = Modifier.fillMaxWidth())
        Choix(InclusionAesh.NATURES_PLAGE.map { it to InclusionAesh.libelleNaturePlage(it) }, nature) { nature = it }
        Bouton("Ajouter la plage") {
            val (p, err) = InclusionAesh.plage(jour ?: 0, debut, fin, nature)
            g.erreur = err
            if (p != null) { plages = plages + p; jour = null; debut = ""; fin = ""; conflits = emptyList() }
        }
    }
}

@Composable
private fun DialogueNotes(modele: AppModele, g: Gestes, a: fr.scolia.mobile.core.MonAccompagne, fermer: () -> Unit) {
    var texte by remember { mutableStateOf("") }
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!g.envoi) fermer() },
        title = { Text("Notes — ${a.prenom} ${a.nom}") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Chargeur("inclusion-notes-${a.accompagnementId}", modele::sessionPerdue, { direct(ouNull { modele.client!!.notesAccompagnement(a.accompagnementId) }) }) { notes, recharger ->
                    if (notes == null) Text(InclusionAesh.INDISPONIBLE)
                    else if (notes.isEmpty()) Text("Aucune note.")
                    notes?.forEach { n -> Ligne(dateFr(n.creeLe), n.texte) }
                    OutlinedTextField(texte, { texte = it }, label = { Text("Nouvelle note (600 caractères au plus)") }, minLines = 2, modifier = Modifier.fillMaxWidth())
                    Text("Pas de diagnostic ni de donnée médicale : des observations utiles à l'accompagnement.", style = MaterialTheme.typography.bodySmall)
                    MessageErreur(g.erreur)
                    Bouton("Ajouter la note", actif = !g.envoi) {
                        val err = Inclusion.erreurNote(texte)
                        g.erreur = err
                        if (err == null) {
                            val corps = Inclusion.corpsNote(texte)
                            g.agir("Note ajoutée.", apres = { texte = ""; recharger() }) {
                                modele.cles.executer(Inclusion.intentionNote(a.accompagnementId, corps)) { k -> modele.client!!.noterAccompagnement(a.accompagnementId, corps, k) }
                            }
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = fermer, modifier = Modifier.heightIn(min = 48.dp)) { Text("Fermer") } },
    )
}

// =====================================================================================================================
// IN5a et IN5b : réunions et bilans
// =====================================================================================================================

@Composable
fun EcranInclusionReunions(modele: AppModele) {
    val g = rememberGestes(modele)
    var eleve by remember { mutableStateOf<EleveLigne?>(null) }
    var planifier by remember { mutableStateOf(false) }
    var version by remember { mutableStateOf(0) }
    var bilanA by remember { mutableStateOf<fr.scolia.mobile.core.BilanARediger?>(null) }
    val langue = InclusionIn10b.langueDemandee(java.util.Locale.getDefault().language)
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Réunions et bilans")
        Chargeur("inclusion-reunions-moi-${langue ?: "fr"}", modele::sessionPerdue, {
            direct(ouNull { modele.client!!.mesConvocations(langue) } to ouNull { modele.client!!.mesBilansARediger() })
        }) { (convocations, bilans), recharger ->
            Retour(g)
            Rubrique("Mes convocations")
            if (convocations.isNullOrEmpty()) Text("Aucune convocation.")
            convocations?.forEach { c -> Convoc(c) }
            if (!bilans.isNullOrEmpty()) {
                Rubrique("Bilans à rédiger")
                bilans.forEach { b ->
                    Ligne(InclusionReunions.libelleABilan(b, ::dateFr), if (b.dejaRediges.isEmpty()) null else "Déjà rédigé : " + b.dejaRediges.joinToString(", "))
                    Bouton("Rédiger un bilan", desc = "Rédiger un bilan pour ${b.prenom} ${b.nom}") { g.erreur = null; g.message = null; bilanA = b }
                }
            }
            bilanA?.let { b -> DialogueBilan(modele, g, b, fermer = { bilanA = null }, apres = { bilanA = null; recharger() }) }
        }
        Rubrique("Réunions d'un élève")
        ChoixEleve(modele, eleve) { eleve = it }
        eleve?.let { e ->
            Button(onClick = { g.erreur = null; g.message = null; planifier = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Planifier une réunion") }
            ReunionsEleve(modele, g, e, version)
            if (planifier) DialoguePlanifier(modele, g, e, fermer = { planifier = false }, apres = { planifier = false; version++ })
        }
    }
}

@Composable
private fun Convoc(c: MaConvocation) {
    Column(Modifier.padding(vertical = 4.dp)) {
        Ligne(
            "${InclusionIn10b.libelleNature(c.nature)} — ${c.prenom} ${c.nom}",
            listOfNotNull(InclusionIn10b.quand(c, ::dateFr), c.lieu?.takeIf { it.isNotBlank() }).joinToString(" — "),
            droite = InclusionIn10b.libelleStatut(c.statut),
        )
        Text("Vous êtes convoqué en tant que : ${InclusionReunions.libelleQualite(c.qualite)}", style = MaterialTheme.typography.bodySmall)
        c.releve?.takeIf { it.isNotEmpty() }?.forEach { Text("• ${InclusionIn10b.libelleDecision(it)}", style = MaterialTheme.typography.bodySmall) }
        HorizontalDivider()
    }
}

@Composable
private fun ReunionsEleve(modele: AppModele, g: Gestes, e: EleveLigne, version: Int) {
    var tenir by remember { mutableStateOf<ReunionVue?>(null) }
    var reporter by remember { mutableStateOf<ReunionVue?>(null) }
    var annuler by remember { mutableStateOf<ReunionVue?>(null) }
    var convoquer by remember { mutableStateOf<ReunionVue?>(null) }
    var retirer by remember { mutableStateOf<Pair<ReunionVue, fr.scolia.mobile.core.ConvoqueVue>?>(null) }
    var diffuser by remember { mutableStateOf<ReunionVue?>(null) }
    var crDe by remember { mutableStateOf<ReunionVue?>(null) }
    var bilansDe by remember { mutableStateOf<ReunionVue?>(null) }
    Chargeur("inclusion-reunions-${e.id}-$version", modele::sessionPerdue, { direct(ouNull { modele.client!!.reunionsEleve(e.id) }) }) { liste, recharger ->
        if (liste == null) { Text(InclusionReunions.INDISPONIBLE); return@Chargeur }
        if (liste.isEmpty()) Text("Aucune réunion pour cet élève.")
        InclusionReunions.trier(liste).forEach { r ->
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Ligne(InclusionReunions.titre(r), InclusionReunions.detail(r, ::dateFr), droite = InclusionIn10b.libelleStatut(r.statut))
                    r.annuleeMotif?.let { Text("Annulée : ${InclusionReunions.libelleMotifAnnulation(it)}", style = MaterialTheme.typography.bodySmall) }
                    r.convoques.forEach { c ->
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text("• ${InclusionReunions.libelleConvoque(c)}", Modifier.weight(1f), style = MaterialTheme.typography.bodySmall)
                            if (InclusionReunions.modifiable(r)) {
                                TextButton(onClick = { g.erreur = null; g.message = null; retirer = r to c }, modifier = Modifier.heightIn(min = 48.dp).semantics { contentDescription = "Retirer la convocation de ${InclusionReunions.libelleConvoque(c)}" }) { Text("Retirer") }
                            }
                        }
                    }
                    r.decisions.forEach { Text("Décision : ${InclusionIn10b.libelleDecision(it)}", style = MaterialTheme.typography.bodySmall) }
                    r.diffuseLe?.let { Text("Relevé diffusé le ${dateFr(it)}", style = MaterialTheme.typography.bodySmall) }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (InclusionReunions.modifiable(r)) {
                            Bouton("Convoquer", desc = "Convoquer à la réunion du ${dateFr(r.jour)}") { g.erreur = null; g.message = null; convoquer = r }
                            Bouton("Reporter", desc = "Reporter la réunion du ${dateFr(r.jour)}") { g.erreur = null; g.message = null; reporter = r }
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (InclusionReunions.modifiable(r)) {
                            Bouton("Tenue", desc = "Déclarer tenue la réunion du ${dateFr(r.jour)}") { g.erreur = null; g.message = null; tenir = r }
                            Bouton("Annuler", desc = "Annuler la réunion du ${dateFr(r.jour)}") { g.erreur = null; g.message = null; annuler = r }
                        }
                        if (InclusionReunions.diffusable(r)) Bouton("Diffuser le relevé", desc = "Diffuser le relevé de la réunion du ${dateFr(r.jour)}") { g.erreur = null; g.message = null; diffuser = r }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Bouton("Bilans", desc = "Bilans de la réunion du ${dateFr(r.jour)}") { g.erreur = null; g.message = null; bilansDe = r }
                        Bouton("Compte rendu", desc = "Comptes rendus de la réunion du ${dateFr(r.jour)}") { g.erreur = null; g.message = null; crDe = r }
                    }
                }
            }
        }
        val fin: () -> Unit = { recharger() }
        reporter?.let { r -> DialogueReport(modele, g, r, { reporter = null }) { reporter = null; fin() } }
        annuler?.let { r -> DialogueAnnulation(modele, g, r, { annuler = null }) { annuler = null; fin() } }
        convoquer?.let { r -> DialogueConvoquer(modele, g, r, { convoquer = null }) { convoquer = null; fin() } }
        tenir?.let { r -> DialogueTenue(modele, g, r, { tenir = null }) { tenir = null; fin() } }
        crDe?.let { r -> DialogueComptesRendus(modele, g, r) { crDe = null } }
        bilansDe?.let { r -> DialogueBilansReunion(modele, g, r) { bilansDe = null } }
        retirer?.let { (r, c) ->
            Dialogue(
                "Retirer cette convocation ?", g, "Retirer",
                surOk = {
                    g.agir(InclusionReunions.DECONVOQUE, apres = { retirer = null; fin() }) {
                        modele.cles.executer("reunion-deconvoquer:${r.id}:${c.id}") { k -> modele.client!!.deconvoquer(r.id, c.id, k) }
                    }
                },
                fermer = { retirer = null },
            ) { Text(InclusionReunions.libelleConvoque(c)) }
        }
        diffuser?.let { r ->
            Dialogue(
                "Diffuser le relevé ?", g, "Diffuser",
                surOk = {
                    g.agir(InclusionReunions.DIFFUSEE, apres = { diffuser = null; fin() }) {
                        modele.cles.executer(InclusionReunions.intentionDiffusion(r.id)) { k -> modele.client!!.diffuserReleve(r.id, k) }
                    }
                },
                fermer = { diffuser = null },
            ) {
                Text(InclusionReunions.titre(r), style = MaterialTheme.typography.titleSmall)
                Text("Les décisions codées sont envoyées à la famille et à l'élève. Le compte rendu, lui, n'est jamais diffusé. Cette action ne peut pas être annulée.", style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

@Composable
private fun DialoguePlanifier(modele: AppModele, g: Gestes, e: EleveLigne, fermer: () -> Unit, apres: () -> Unit) {
    var nature by remember { mutableStateOf<String?>(null) }
    var jour by remember { mutableStateOf("") }
    var heure by remember { mutableStateOf("") }
    var lieu by remember { mutableStateOf("") }
    Dialogue(
        "Planifier une réunion", g, "Planifier",
        surOk = {
            val err = InclusionReunions.erreurPlanification(e.id, nature, jour, heure)
            if (err != null) g.erreur = err else {
                val corps = InclusionReunions.corpsPlanification(e.id, nature!!, jour, heure, lieu)
                g.agir(InclusionReunions.PLANIFIEE, apres = apres) {
                    modele.cles.executer(InclusionReunions.intentionPlanifier(corps)) { k -> modele.client!!.planifierReunion(corps, k) }
                }
            }
        },
        fermer = fermer,
    ) {
        Text("${e.prenom} ${e.nom}", style = MaterialTheme.typography.titleSmall)
        Choix(InclusionReunions.NATURES.map { it to InclusionIn10b.libelleNature(it) }, nature) { nature = it; g.erreur = null }
        OutlinedTextField(jour, { jour = it.take(10) }, label = { Text("Date (AAAA-MM-JJ)") }, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(heure, { heure = it.take(8) }, label = { Text("Heure (facultatif, 14 h 30)") }, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(lieu, { lieu = it.take(120) }, label = { Text("Lieu (facultatif)") }, modifier = Modifier.fillMaxWidth())
    }
}

@Composable
private fun DialogueReport(modele: AppModele, g: Gestes, r: ReunionVue, fermer: () -> Unit, apres: () -> Unit) {
    var jour by remember { mutableStateOf("") }
    var heure by remember { mutableStateOf("") }
    Dialogue(
        "Reporter la réunion", g, "Reporter",
        surOk = {
            val err = InclusionReunions.erreurReport(jour, heure)
            if (err != null) g.erreur = err else {
                val corps = InclusionReunions.corpsReport(jour, heure)
                g.agir(InclusionReunions.REPORTEE, apres = apres) {
                    modele.cles.executer(InclusionReunions.intentionReport(r.id, corps)) { k -> modele.client!!.reporterReunion(r.id, corps, k) }
                }
            }
        },
        fermer = fermer,
    ) {
        Text(InclusionReunions.titre(r), style = MaterialTheme.typography.titleSmall)
        Text("Les convoqués sont prévenus du nouveau jour.", style = MaterialTheme.typography.bodySmall)
        OutlinedTextField(jour, { jour = it.take(10) }, label = { Text("Nouvelle date (AAAA-MM-JJ)") }, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(heure, { heure = it.take(8) }, label = { Text("Heure (facultatif)") }, modifier = Modifier.fillMaxWidth())
    }
}

@Composable
private fun DialogueAnnulation(modele: AppModele, g: Gestes, r: ReunionVue, fermer: () -> Unit, apres: () -> Unit) {
    var motif by remember { mutableStateOf<String?>(null) }
    Dialogue(
        "Annuler la réunion ?", g, "Annuler la réunion",
        surOk = {
            val err = InclusionReunions.erreurMotif(motif)
            if (err != null) g.erreur = err else {
                val corps = AnnulerReunionBody(motif!!)
                g.agir(InclusionReunions.ANNULEE, apres = apres) {
                    modele.cles.executer(InclusionReunions.intentionAnnulation(r.id, corps)) { k -> modele.client!!.annulerReunion(r.id, corps, k) }
                }
            }
        },
        fermer = fermer,
    ) {
        Text(InclusionReunions.titre(r), style = MaterialTheme.typography.titleSmall)
        Text("Une réunion annulée ne peut pas être rétablie.", style = MaterialTheme.typography.bodySmall)
        Choix(InclusionReunions.MOTIFS_ANNULATION.map { it to InclusionReunions.libelleMotifAnnulation(it) }, motif) { motif = it; g.erreur = null }
    }
}

@Composable
private fun DialogueConvoquer(modele: AppModele, g: Gestes, r: ReunionVue, fermer: () -> Unit, apres: () -> Unit) {
    var qualite by remember { mutableStateOf<String?>(null) }
    var agent by remember { mutableStateOf<Pair<String, String>?>(null) }
    var nom by remember { mutableStateOf("") }
    Dialogue(
        "Convoquer", g, "Convoquer",
        surOk = {
            val err = InclusionReunions.erreurConvoque(qualite, agent?.first, nom)
            if (err != null) g.erreur = err else {
                val corps: AjouterConvoqueBody = InclusionReunions.corpsConvoque(qualite!!, agent?.first, nom)
                g.agir(InclusionReunions.CONVOQUE, apres = apres) {
                    modele.cles.executer(InclusionReunions.intentionConvoque(r.id, corps)) { k -> modele.client!!.convoquer(r.id, corps, k) }
                }
            }
        },
        fermer = fermer,
    ) {
        Text(InclusionReunions.titre(r), style = MaterialTheme.typography.titleSmall)
        Choix(InclusionReunions.QUALITES.map { it to InclusionReunions.libelleQualite(it) }, qualite) { qualite = it; g.erreur = null }
        Text("Personne de l'établissement")
        ChoixAgent(modele, agent?.second) { id, n -> agent = if (id != null && n != null) id to n else null }
        Text("ou intervenant extérieur")
        OutlinedTextField(nom, { nom = it.take(80) }, label = { Text("Nom de l'intervenant") }, modifier = Modifier.fillMaxWidth())
        Text("La famille et l'élève sont convoqués depuis le web.", style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun DialogueTenue(modele: AppModele, g: Gestes, r: ReunionVue, fermer: () -> Unit, apres: () -> Unit) {
    var presents by remember(r.id) { mutableStateOf(r.convoques.associate { it.id to (it.present ?: true) }) }
    var decisions by remember(r.id) { mutableStateOf(setOf<String>()) }
    Dialogue(
        "Déclarer la réunion tenue ?", g, "Enregistrer",
        surOk = {
            val corps = InclusionReunions.corpsTenue(presents, InclusionReunions.DECISIONS.filter { it in decisions })
            g.agir(InclusionReunions.TENUE, apres = apres) {
                modele.cles.executer(InclusionReunions.intentionTenue(r.id)) { k -> modele.client!!.tenirReunion(r.id, corps, k) }
            }
        },
        fermer = fermer,
    ) {
        Text(InclusionReunions.titre(r), style = MaterialTheme.typography.titleSmall)
        Text("Présences", style = MaterialTheme.typography.titleSmall)
        if (r.convoques.isEmpty()) Text("Aucun convoqué.")
        r.convoques.forEach { c ->
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                Checkbox(checked = presents[c.id] == true, onCheckedChange = { v -> presents = presents + (c.id to v) })
                Text(InclusionReunions.libelleConvoque(c).substringBefore(" — "), Modifier.padding(start = 8.dp))
            }
        }
        Text("Décisions prises (codées)", style = MaterialTheme.typography.titleSmall)
        InclusionReunions.DECISIONS.forEach { d ->
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                Checkbox(checked = d in decisions, onCheckedChange = { v -> decisions = if (v) decisions + d else decisions - d })
                Text(InclusionIn10b.libelleDecision(fr.scolia.mobile.core.DecisionConvocation(d)), Modifier.padding(start = 8.dp))
            }
        }
        Text("Les décisions sur les mesures se saisissent depuis le web. Le compte rendu s'écrit après la tenue.", style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun DialogueComptesRendus(modele: AppModele, g: Gestes, r: ReunionVue, fermer: () -> Unit) {
    var texte by remember { mutableStateOf("") }
    var avertissement by remember { mutableStateOf(false) }
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!g.envoi) fermer() },
        title = { Text("Comptes rendus") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Chargeur("inclusion-cr-${r.id}", modele::sessionPerdue, { direct(ouNull { modele.client!!.comptesRendus(r.id) }) }) { l, recharger ->
                    if (l == null) Text(InclusionReunions.INDISPONIBLE)
                    else if (l.isEmpty()) Text("Aucun compte rendu.")
                    l?.forEach { c -> Ligne(dateFr(c.le), c.texte) }
                    OutlinedTextField(texte, { texte = it }, label = { Text("Nouveau compte rendu") }, minLines = 3, modifier = Modifier.fillMaxWidth())
                    Text("Éléments pédagogiques seulement, sans diagnostic. Ce texte n'est jamais diffusé aux familles.", style = MaterialTheme.typography.bodySmall)
                    if (avertissement) Text(InclusionReunions.AVERTISSEMENT_DIAGNOSTIC, color = MaterialTheme.colorScheme.error)
                    MessageErreur(g.erreur)
                    Bouton("Ajouter le compte rendu", actif = !g.envoi) {
                        val err = InclusionReunions.erreurCompteRendu(texte)
                        g.erreur = err
                        if (err == null) {
                            val corps = NouveauCompteRenduBody(texte.trim())
                            g.agir("Compte rendu ajouté.", apres = { texte = ""; recharger() }) {
                                val rep = modele.cles.executer(InclusionReunions.intentionCompteRendu(r.id, corps)) { k -> modele.client!!.ajouterCompteRendu(r.id, corps, k) }
                                avertissement = rep.avertissement
                            }
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = fermer, modifier = Modifier.heightIn(min = 48.dp)) { Text("Fermer") } },
    )
}

@Composable
private fun DialogueBilansReunion(modele: AppModele, g: Gestes, r: ReunionVue, fermer: () -> Unit) {
    var limite by remember { mutableStateOf("") }
    var confirmer by remember { mutableStateOf(false) }
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!g.envoi) fermer() },
        title = { Text("Bilans des professeurs") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Chargeur("inclusion-bilans-${r.id}", modele::sessionPerdue, { direct(ouNull { modele.client!!.bilansReunion(r.id) }) }) { b, recharger ->
                    if (b == null) { Text(InclusionReunions.INDISPONIBLE); return@Chargeur }
                    Text(InclusionReunions.libelleDemande(b.demande, ::dateFr))
                    if (b.bilans.isEmpty()) Text("Aucun bilan reçu.")
                    b.bilans.forEach { x -> Ligne(x.matiere + " — " + dateFr(x.le), x.texte) }
                    if (b.demande == null && InclusionReunions.modifiable(r)) {
                        OutlinedTextField(limite, { limite = it.take(10) }, label = { Text("Date limite (AAAA-MM-JJ, facultative)") }, modifier = Modifier.fillMaxWidth())
                        MessageErreur(g.erreur)
                        Bouton("Demander les bilans", actif = !g.envoi) {
                            if (limite.isNotBlank() && !InclusionAesh.dateValide(limite)) g.erreur = "Date limite invalide (AAAA-MM-JJ)." else { g.erreur = null; confirmer = true }
                        }
                    }
                    if (confirmer) {
                        Dialogue(
                            "Demander les bilans ?", g, "Demander",
                            surOk = {
                                val corps = DemanderBilansBody(limite.trim().ifBlank { null })
                                g.agir(InclusionReunions.BILANS_DEMANDES, apres = { confirmer = false; recharger() }) {
                                    modele.cles.executer(InclusionReunions.intentionDemandeBilans(r.id, corps)) { k -> modele.client!!.demanderBilans(r.id, corps, k) }
                                }
                            },
                            fermer = { confirmer = false },
                        ) { Text("Les professeurs de l'élève sont invités à rédiger leur bilan avant la réunion.") }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = fermer, modifier = Modifier.heightIn(min = 48.dp)) { Text("Fermer") } },
    )
}

@Composable
private fun DialogueBilan(modele: AppModele, g: Gestes, b: fr.scolia.mobile.core.BilanARediger, fermer: () -> Unit, apres: () -> Unit) {
    var matiere by remember { mutableStateOf("") }
    var texte by remember { mutableStateOf("") }
    Dialogue(
        "Rédiger un bilan", g, "Envoyer le bilan",
        surOk = {
            val err = InclusionReunions.erreurBilan(matiere, texte)
            if (err != null) g.erreur = err else {
                val corps = NouveauBilanBody(matiere.trim(), texte.trim())
                g.agir(InclusionReunions.BILAN_ENVOYE, apres = apres) {
                    modele.cles.executer(InclusionReunions.intentionBilan(b.reunionId, corps)) { k -> modele.client!!.saisirBilan(b.reunionId, corps, k) }
                }
            }
        },
        fermer = fermer,
    ) {
        Text(InclusionReunions.libelleABilan(b, ::dateFr), style = MaterialTheme.typography.titleSmall)
        OutlinedTextField(matiere, { matiere = it.take(InclusionReunions.MATIERE_MAX) }, label = { Text("Matière") }, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(texte, { texte = it }, label = { Text("Bilan") }, minLines = 4, modifier = Modifier.fillMaxWidth())
        Text("Éléments pédagogiques seulement, sans diagnostic.", style = MaterialTheme.typography.bodySmall)
    }
}
