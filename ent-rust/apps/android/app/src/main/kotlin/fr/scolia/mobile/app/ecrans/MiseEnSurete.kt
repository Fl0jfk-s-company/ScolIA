package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AlerteSurete
import fr.scolia.mobile.core.DeclencherAlerteBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MiseEnSurete
import fr.scolia.mobile.core.PointageAlerteBody
import fr.scolia.mobile.core.PresentsAlerte
import androidx.compose.ui.platform.LocalContext
import fr.scolia.mobile.core.ConsignePpms
import fr.scolia.mobile.core.ConsignesHorsLigne
import fr.scolia.mobile.core.consignesPpms
import fr.scolia.mobile.core.SignalerDanger
import fr.scolia.mobile.core.SignalerDangerBody
import fr.scolia.mobile.core.signalerDanger
import fr.scolia.mobile.core.alerteOuverte
import fr.scolia.mobile.core.confirmerAlerte
import fr.scolia.mobile.core.declencherAlerte
import fr.scolia.mobile.core.ficheEleve
import fr.scolia.mobile.core.leverAlerte
import fr.scolia.mobile.core.pointerAlerte
import fr.scolia.mobile.core.presentsAlerte
import kotlinx.coroutines.launch

/** Déclaration de l'écran du module « Mise en sûreté » (une ligne dans [RegistreEcrans]). */
val ecranMiseEnSurete = EcranDeclare(MiseEnSurete.MODULE) { m, c, _ -> EcranMiseEnSurete(m, passkey = c.me.passkeyCount > 0) }

/** Signal d'un témoin (AS10) : nature, lieu, confirmation. */
val ecranSignalerDanger = EcranDeclare(SignalerDanger.MODULE) { m, _, _ -> EcranSignalerDanger(m) }

@Composable
fun EcranSignalerDanger(modele: AppModele) {
    val client = modele.client!!
    var kind by remember { mutableStateOf("intrusion") }
    var lieu by remember { mutableStateOf("") }
    var aConfirmer by remember { mutableStateOf<SignalerDangerBody?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    var consignes by remember { mutableStateOf<List<ConsignePpms>>(emptyList()) }
    val portee = rememberCoroutineScope()
    var horsLigne by remember { mutableStateOf(false) }
    val memoire = LocalContext.current.getSharedPreferences("scolia_ppms", android.content.Context.MODE_PRIVATE)
    LaunchedEffect(Unit) {
        // Lecture de confort : son échec ne doit jamais gêner le signalement ; sans réseau, la dernière copie s'affiche.
        consignes = try {
            client.consignesPpms().also { memoire.edit().putString("consignes", ConsignesHorsLigne.aGarder(it)).apply() }
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            horsLigne = true
            ConsignesHorsLigne.relire(memoire.getString("consignes", null))
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Signaler un danger")
        Text("En cas d'urgence, appelez d'abord le 17, le 18 ou le 112.")
        info?.let {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("danger-info")) { Text(it, Modifier.padding(16.dp)) }
        }
        MessageErreur(erreur)
        Column(Modifier.selectableGroup()) {
            MiseEnSurete.KINDS.forEach { k ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = kind == k, role = Role.RadioButton, onClick = { kind = k }),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = kind == k, onClick = null)
                    Text(MiseEnSurete.libelleKind(k), Modifier.padding(start = 8.dp))
                }
            }
        }
        OutlinedTextField(
            value = lieu,
            onValueChange = { lieu = it.take(SignalerDanger.LIEU_MAX) },
            label = { Text("Lieu") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("danger-lieu"),
        )
        Button(
            enabled = !envoi && SignalerDanger.envoyable(SignalerDangerBody(kind, lieu)),
            onClick = { erreur = null; info = null; aConfirmer = SignalerDangerBody(kind, lieu.trim()) },
            modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("danger-signaler"),
        ) { Text("Signaler") }
        if (consignes.isNotEmpty()) Titre(if (horsLigne) "Consignes PPMS (copie enregistrée)" else "Consignes PPMS")
        consignes.forEach { c ->
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(16.dp)) {
                    Text(c.titre, fontWeight = FontWeight.Bold)
                    Text(c.contenu)
                }
            }
        }
    }

    aConfirmer?.let { b ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) aConfirmer = null },
            title = { Text("Signaler ce danger ?") },
            text = { Text("La direction reçoit votre nom, la nature et le lieu.") },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.testTag("danger-confirmer"),
                    onClick = {
                        envoi = true
                        portee.launch {
                            try {
                                modele.cles.executer(SignalerDanger.intention(b)) { k -> client.signalerDanger(b, k) }
                                info = SignalerDanger.MESSAGE_ENVOYE
                                lieu = ""
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.HorsLigne) {
                                erreur = SignalerDanger.MESSAGE_COUPURE
                            } catch (e: Exception) {
                                erreur = e.message
                            } finally {
                                envoi = false
                                aConfirmer = null
                            }
                        }
                    },
                ) { Text("Signaler") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { aConfirmer = null }) { Text("Annuler") } },
        )
    }
}

private class EtatAlerte(val alerte: AlerteSurete?, val presents: PresentsAlerte?)

/** Ce que la personne doit confirmer avant l'envoi. */
private sealed interface GesteSurete {
    data class Declencher(val corps: DeclencherAlerteBody) : GesteSurete
    data class Lever(val alerte: AlerteSurete) : GesteSurete
    data class Pointer(val corps: PointageAlerteBody, val nom: String) : GesteSurete
}

/**
 * Accueil et sûreté (socle 14, AC4a), alerte de mise en sûreté : déclencher (réelle ou exercice, jamais confondus), voir qui
 * est là, pointer les élèves « en sécurité » ou « manquant », lever. Le serveur décide de tout (droit, une seule alerte
 * ouverte, heures). Lecture directe, aucune copie hors ligne ; chaque écriture passe par une confirmation. Les noms d'élèves
 * se lisent un à un avec les droits de la personne et restent en mémoire.
 */
@Composable
fun EcranMiseEnSurete(modele: AppModele, passkey: Boolean = false) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var kind by remember { mutableStateOf(MiseEnSurete.KINDS.first()) }
    var exercice by remember { mutableStateOf(false) }
    var geste by remember { mutableStateOf<GesteSurete?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    // L'alerte que je viens de déclencher, tant que je n'ai pas confirmé ni choisi « Plus tard ».
    var aConfirmer by remember { mutableStateOf<String?>(null) }
    val noms = remember { mutableStateMapOf<String, String?>() }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mise en sûreté")
        info?.let {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("surete-info")) { Text(it, Modifier.padding(16.dp)) }
        }
        MessageErreur(erreur)
        aConfirmer?.takeIf { passkey }?.let { id ->
            EncartConfirmationAlerte(modele, id, { preuve -> client.confirmerAlerte(id, preuve) }) { aConfirmer = null }
        }
        Chargeur(version, modele::sessionPerdue, {
            val a = client.alerteOuverte()
            // Levée entre les deux lectures : le serveur répond 409 aux présents, l'état « aucune alerte » est alors le bon.
            val p = a?.let { try { client.presentsAlerte() } catch (e: ErreurApi.Refus) { if (e.statut == 409) null else throw e } }
            Lecture(if (a != null && p == null) EtatAlerte(null, null) else EtatAlerte(a, p), false, System.currentTimeMillis())
        }) { etat, recharger ->
            val alerte = etat.alerte
            if (alerte == null) {
                Text("Aucune alerte en cours.", style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("surete-aucune"))
                Column(Modifier.selectableGroup()) {
                    MiseEnSurete.KINDS.forEach { k ->
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = kind == k, role = Role.RadioButton, onClick = { kind = k }),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RadioButton(selected = kind == k, onClick = null)
                            Text(MiseEnSurete.libelleKind(k), Modifier.padding(start = 8.dp))
                        }
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Switch(checked = exercice, onCheckedChange = { exercice = it }, modifier = Modifier.testTag("surete-exercice"))
                    Text("Exercice (pas une alerte réelle)", Modifier.padding(start = 8.dp))
                }
                Button(
                    onClick = { erreur = null; info = null; geste = GesteSurete.Declencher(DeclencherAlerteBody(kind, exercice)) },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("surete-declencher"),
                ) { Text(if (exercice) "Lancer l'exercice" else "Déclencher l'alerte") }
            } else {
                Text(
                    "${MiseEnSurete.titre(alerte)} depuis ${MiseEnSurete.heure(alerte.declencheeLe)}",
                    style = MaterialTheme.typography.titleMedium,
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("surete-en-cours"),
                )
                etat.presents?.let { p ->
                    Text(MiseEnSurete.resume(p), modifier = Modifier.testTag("surete-resume"))
                    val ids = p.aChercher.take(MAX_NOMS)
                    LaunchedEffect(ids) {
                        // Sans droit de lecture du nom (403, 404) : référence courte. Autre échec : on réessaiera, rien n'est mémorisé.
                        ids.filter { it !in noms }.forEach { id ->
                            try {
                                noms[id] = client.ficheEleve(id).let { "${it.prenom} ${it.nom}" }
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.Interdit) {
                                noms[id] = null
                            } catch (e: ErreurApi.Introuvable) {
                                noms[id] = null
                            } catch (e: Exception) {
                                // réessai au prochain rechargement
                            }
                        }
                    }
                    if (p.aChercher.isEmpty()) Text(MiseEnSurete.messageListeVide(p), Modifier.testTag("surete-liste-vide"))
                    else Titre("À chercher")
                    ids.forEach { id ->
                        val nom = MiseEnSurete.nomOuReference(id, noms[id])
                        Text(nom)
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            MiseEnSurete.STATUTS_POINTAGE.forEach { s ->
                                OutlinedButton(
                                    onClick = { erreur = null; geste = GesteSurete.Pointer(PointageAlerteBody(id, s), nom) },
                                    modifier = Modifier.heightIn(min = 48.dp).testTag("surete-pointer-$s-$id"),
                                ) { Text(MiseEnSurete.libelleStatut(s)) }
                            }
                        }
                        HorizontalDivider()
                    }
                    if (p.aChercher.size > ids.size) Text("Et ${p.aChercher.size - ids.size} autres : voir la liste complète sur le web.")
                }
                Button(
                    onClick = { erreur = null; info = null; geste = GesteSurete.Lever(alerte) },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("surete-lever"),
                ) { Text("Lever l'alerte") }
            }
            TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
        }
    }

    geste?.let { g ->
        val (titre, texte, bouton) = when (g) {
            is GesteSurete.Declencher -> Triple(MiseEnSurete.questionDeclencher(g.corps), MiseEnSurete.avertissementDeclencher(g.corps), if (g.corps.exercice) "Lancer l'exercice" else "Déclencher")
            is GesteSurete.Lever -> Triple("Lever l'alerte ?", "${MiseEnSurete.titre(g.alerte)}. Une alerte levée ne se rouvre pas : il faudrait en déclencher une nouvelle.", "Lever l'alerte")
            is GesteSurete.Pointer -> Triple("${g.nom} : ${MiseEnSurete.libelleStatut(g.corps.statut).lowercase()} ?", "Le pointage est enregistré avec votre nom et l'heure.", MiseEnSurete.libelleStatut(g.corps.statut))
        }
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) geste = null },
            title = { Text(titre) },
            text = { Text(texte) },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.testTag("surete-confirmer"),
                    onClick = {
                        envoi = true
                        portee.launch {
                            erreur = null
                            try {
                                when (g) {
                                    is GesteSurete.Declencher -> {
                                        val a = modele.cles.executer(MiseEnSurete.intentionDeclencher(g.corps), MiseEnSurete.FAMILLE_DECLENCHER) { k -> client.declencherAlerte(g.corps, k) }
                                        info = MiseEnSurete.infoDeclenchee(a)
                                        aConfirmer = a.id
                                    }
                                    is GesteSurete.Lever -> {
                                        modele.cles.executer(MiseEnSurete.intentionLever(g.alerte.id)) { k -> client.leverAlerte(g.alerte.id, k) }
                                        info = "Alerte levée."
                                        aConfirmer = null
                                        noms.clear()
                                    }
                                    is GesteSurete.Pointer -> {
                                        modele.cles.executer(MiseEnSurete.intentionPointer(g.corps), MiseEnSurete.famillePointer(g.corps)) { k -> client.pointerAlerte(g.corps, k) }
                                        info = "${g.nom} : ${MiseEnSurete.libelleStatut(g.corps.statut).lowercase()}."
                                    }
                                }
                                version++
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.HorsLigne) {
                                erreur = MiseEnSurete.MESSAGE_COUPURE
                                version++
                            } catch (e: Exception) {
                                // « Une alerte est déjà ouverte », droit retiré : message du serveur, puis état relu.
                                erreur = e.message
                                version++
                            } finally {
                                envoi = false
                                geste = null
                            }
                        }
                    },
                ) { Text(bouton) }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { geste = null }) { Text("Annuler") } },
        )
    }
}

/** Au plus ce nombre de noms demandés d'un coup : le reste se lit sur le web. */
private const val MAX_NOMS = 40
