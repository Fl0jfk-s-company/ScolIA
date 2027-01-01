package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AvisConseil
import fr.scolia.mobile.core.AvisConseilBody
import fr.scolia.mobile.core.ConseilResume
import fr.scolia.mobile.core.ConseilsSeance
import fr.scolia.mobile.core.EleveSeanceConseil
import fr.scolia.mobile.core.EmargementConseilBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.ExamenConseil
import fr.scolia.mobile.core.FicheConseil
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.arreterEnLotConseil
import fr.scolia.mobile.core.arreterExamenConseil
import fr.scolia.mobile.core.avisDuConseil
import fr.scolia.mobile.core.cloturerSeanceConseil
import fr.scolia.mobile.core.conseilsDeClasse
import fr.scolia.mobile.core.deposerAvisConseil
import fr.scolia.mobile.core.emargerConseil
import fr.scolia.mobile.core.examensConseil
import fr.scolia.mobile.core.ficheConseil
import fr.scolia.mobile.core.ouvrirSeanceConseil
import kotlinx.coroutines.launch

// Conseil de classe (socle 23) : mes conseils, avis pendant la préparation, puis la séance (émargement, appréciation et
// mentions, clôture). Planification et procès-verbal : web. Le serveur juge chaque geste.

private fun <T> lue(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

val ecranConseilsSeance = EcranDeclare(ConseilsSeance.MODULE) { m, _, _ ->
    EcranConseilsSeance(m)
}

@Composable
fun EcranConseilsSeance(modele: AppModele) {
    val client = modele.client!!
    var ouvert by rememberSaveable { mutableStateOf<String?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Conseil de classe")
        val id = ouvert
        if (id == null) {
            Chargeur("conseils-seance", modele::sessionPerdue, { lue<List<ConseilResume>>(client.conseilsDeClasse()) }) { liste, _ ->
                if (liste.isEmpty()) Text("Aucun conseil de classe ne vous concerne.")
                liste.forEach { c ->
                    Ligne("${c.classe} · ${c.periode}", "${c.debutLocal}${c.salle?.let { " · $it" } ?: ""}", droite = ConseilsSeance.libelleEtat(c.etat))
                    TextButton(onClick = { ouvert = c.id }, modifier = Modifier.heightIn(min = 48.dp).testTag("conseil-${c.id}")) { Text("Ouvrir ${c.classe}") }
                }
            }
        } else {
            TextButton(onClick = { ouvert = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Tous les conseils") }
            Fiche(modele, id)
        }
    }
}

/** Envoie un geste une seule fois (clé d'idempotence par intention) et dit pourquoi il a échoué. */
@Composable
private fun rememberGesteSeance(modele: AppModele, apres: () -> Unit): GesteSeance {
    val portee = rememberCoroutineScope()
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    return GesteSeance(envoi, erreur) { intention, action ->
        envoi = true
        erreur = null
        portee.launch {
            try {
                modele.cles.executer(intention) { k -> action(k) }
                apres()
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (x: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(x.message)
            } catch (x: ErreurApi.HorsLigne) {
                erreur = "Pas de réseau : rien n'est parti. Réessayez, ce ne sera pas envoyé deux fois."
            } catch (x: Exception) {
                erreur = x.message
            } finally {
                envoi = false
            }
        }
    }
}

private class GesteSeance(val envoi: Boolean, val erreur: String?, val lancer: (String, suspend (String) -> Unit) -> Unit)

@Composable
private fun Fiche(modele: AppModele, id: String) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    Chargeur("conseil-$id-$version", modele::sessionPerdue, {
        val fiche = client.ficheConseil(id)
        // Avis et examens : refusés à qui n'est pas concerné, la fiche reste lisible.
        val avis = try { client.avisDuConseil(id) } catch (e: ErreurApi.Interdit) { emptyList() }
        val examens = if (fiche.conseil.etat == "en_seance" || fiche.conseil.etat == "tenu" || fiche.conseil.etat == "clos") {
            try { client.examensConseil(id) } catch (e: ErreurApi.Interdit) { emptyList() }
        } else {
            emptyList()
        }
        lue(Triple<FicheConseil, List<AvisConseil>, List<ExamenConseil>>(fiche, avis, examens))
    }) { (fiche, avis, examens), _ ->
        val geste = rememberGesteSeance(modele) { version++ }
        Ligne("${fiche.conseil.classe} · ${fiche.conseil.periode}", "${fiche.conseil.debutLocal} · Présidence : ${fiche.conseil.president}", droite = ConseilsSeance.libelleEtat(fiche.conseil.etat))
        MessageErreur(geste.erreur)
        if (ConseilsSeance.peutOuvrirSeance(fiche)) {
            Button(onClick = { geste.lancer("conseil-ouvrir:$id") { k -> client.ouvrirSeanceConseil(id, k) } }, enabled = !geste.envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("conseil-ouvrir")) { Text("Ouvrir la séance") }
        }
        if (ConseilsSeance.peutEmarger(fiche)) Emargement(modele, id, fiche, geste)
        Text("Élèves (${fiche.eleves.size})", style = MaterialTheme.typography.titleSmall)
        fiche.eleves.forEach { e ->
            Eleve(modele, id, fiche, e, avis.filter { it.eleveId == e.eleveId }, examens.firstOrNull { it.eleveId == e.eleveId }, geste)
        }
        if (ConseilsSeance.peutArreter(fiche)) {
            val restants = ConseilsSeance.restants(fiche, examens)
            if (restants.isNotEmpty()) {
                OutlinedButton(onClick = { geste.lancer("conseil-lot:$id:${restants.size}") { k -> client.arreterEnLotConseil(id, restants, k) } }, enabled = !geste.envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("conseil-lot")) {
                    Text("Arrêter les ${restants.size} autres sans remarque")
                }
            } else {
                var confirmer by remember { mutableStateOf(false) }
                if (!confirmer) {
                    Button(onClick = { confirmer = true }, enabled = !geste.envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("conseil-cloturer")) { Text("Clore la séance") }
                } else {
                    Text("Après la clôture, les examens ne se modifient plus et les bulletins les reprennent.")
                    Button(onClick = { geste.lancer("conseil-cloturer:$id") { k -> client.cloturerSeanceConseil(id, k) } }, enabled = !geste.envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("conseil-cloturer-confirmer")) { Text("Confirmer la clôture") }
                    TextButton(onClick = { confirmer = false }, enabled = !geste.envoi, modifier = Modifier.heightIn(min = 48.dp)) { Text("Revenir") }
                }
            }
        }
    }
}

@Composable
private fun Emargement(modele: AppModele, id: String, fiche: FicheConseil, geste: GesteSeance) {
    val client = modele.client!!
    Text("Présents", style = MaterialTheme.typography.titleSmall)
    // Une même personne peut avoir deux rôles (PP et secrétaire) : une seule ligne d'émargement.
    fiche.participants.distinctBy { it.userId }.forEach { p ->
        Text(p.nom)
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.fillMaxWidth()) {
            ConseilsSeance.PRESENCES.forEach { (code, libelle) ->
                FilterChip(
                    selected = p.presence == code,
                    onClick = { geste.lancer("conseil-presence:$id:${p.userId}:$code") { k -> client.emargerConseil(id, EmargementConseilBody(p.userId, code), k) } },
                    enabled = !geste.envoi,
                    label = { Text(libelle) },
                )
            }
        }
        // BUL-464 : le rappel de confidentialité des délégués est noté une fois.
        if (p.role.startsWith("delegue_")) {
            if (p.confidentialiteAcceptee) {
                Text("Confidentialité acceptée", style = MaterialTheme.typography.bodySmall)
            } else {
                TextButton(
                    onClick = { geste.lancer("conseil-confidentialite:$id:${p.userId}") { k -> client.emargerConseil(id, EmargementConseilBody(p.userId, p.presence, true), k) } },
                    enabled = !geste.envoi && ConseilsSeance.PRESENCES.any { it.first == p.presence },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Confidentialité rappelée et acceptée") }
            }
        }
    }
}

@Composable
private fun Eleve(
    modele: AppModele, id: String, fiche: FicheConseil, e: EleveSeanceConseil, avis: List<AvisConseil>, examen: ExamenConseil?, geste: GesteSeance,
) {
    val client = modele.client!!
    var deplie by rememberSaveable(e.eleveId) { mutableStateOf(false) }
    Ligne(e.nom, ConseilsSeance.resumeEleve(e), droite = if (examen?.etat == "arrete") "Arrêté" else null)
    TextButton(onClick = { deplie = !deplie }, modifier = Modifier.heightIn(min = 48.dp).testTag("conseil-eleve-${e.eleveId}")) { Text(if (deplie) "Replier" else "Avis et appréciation (${avis.size} avis)") }
    if (!deplie) return
    avis.forEach { Text((if (it.nature == "note_president") "Note au président : " else "") + "« ${it.texte} »") }
    if (ConseilsSeance.peutDeposerAvis(fiche)) {
        var texte by rememberSaveable(e.eleveId) { mutableStateOf("") }
        OutlinedTextField(texte, { texte = it }, label = { Text("Mon avis") }, modifier = Modifier.fillMaxWidth().testTag("conseil-avis-${e.eleveId}"))
        OutlinedButton(
            onClick = {
                val corps = AvisConseilBody(e.eleveId, "avis", texte.trim())
                geste.lancer("conseil-avis:$id:${e.eleveId}:${texte.hashCode()}") { k -> client.deposerAvisConseil(id, corps, k) }
            },
            enabled = !geste.envoi && ConseilsSeance.avisValide(texte),
            modifier = Modifier.heightIn(min = 48.dp),
        ) { Text("Déposer mon avis") }
    }
    if (ConseilsSeance.peutArreter(fiche)) {
        var appreciation by rememberSaveable(e.eleveId) { mutableStateOf(examen?.appreciation ?: "") }
        var mentions by remember(e.eleveId) { mutableStateOf(examen?.mentions?.toSet() ?: emptySet()) }
        var motif by rememberSaveable(e.eleveId) { mutableStateOf("") }
        OutlinedTextField(appreciation, { appreciation = it }, label = { Text("Appréciation du conseil") }, modifier = Modifier.fillMaxWidth().testTag("conseil-appreciation-${e.eleveId}"))
        fiche.mentions.filter { !it.archivee }.forEach { m ->
            FilterChip(selected = m.id in mentions, onClick = { mentions = if (m.id in mentions) mentions - m.id else mentions + m.id }, label = { Text(m.libelle) }, modifier = Modifier.heightIn(min = 48.dp))
        }
        val dejaArrete = examen?.etat == "arrete"
        if (dejaArrete) OutlinedTextField(motif, { motif = it }, label = { Text("Motif de la modification (obligatoire)") }, modifier = Modifier.fillMaxWidth())
        Button(
            onClick = {
                val corps = ConseilsSeance.corpsArret(e.eleveId, appreciation, mentions, examen, motif)
                geste.lancer("conseil-arret:$id:${e.eleveId}:${corps.hashCode()}") { k -> client.arreterExamenConseil(id, corps, k) }
            },
            enabled = !geste.envoi && (!dejaArrete || motif.isNotBlank()),
            modifier = Modifier.heightIn(min = 48.dp).testTag("conseil-arreter-${e.eleveId}"),
        ) { Text(if (dejaArrete) "Modifier" else "Arrêter") }
    }
}
