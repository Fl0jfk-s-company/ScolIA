package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.viewModelScope
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AppelEntrant
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Individu
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.ParticipantSalle
import fr.scolia.mobile.core.SalleDuJour
import fr.scolia.mobile.core.SourceVisio
import fr.scolia.mobile.core.Visio
import fr.scolia.mobile.core.VisioRdv
import fr.scolia.mobile.core.visioAdmettre
import fr.scolia.mobile.core.visioAppelsEntrants
import fr.scolia.mobile.core.visioDuJour
import fr.scolia.mobile.core.visioEntrer
import fr.scolia.mobile.core.visioEtat
import fr.scolia.mobile.core.visioMesCreneaux
import fr.scolia.mobile.core.visioQuitter
import fr.scolia.mobile.core.visioRefuser
import fr.scolia.mobile.core.visioTerminer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.concurrent.atomic.AtomicBoolean

// Socle 33, VI9 : « Aujourd'hui en visio ». Le serveur décide de chaque entrée ; adresse et jeton en mémoire seulement.

val ecranVisio = EcranDeclare(Visio.MODULE) { m, c, _ -> EcranVisio(m, personnel = c.me.role != "eleve" && c.me.role != "parent") }

/** Exécute un appel et traduit session perdue et version trop ancienne ; les autres erreurs vont à `surErreur`. */
private suspend fun tenter(modele: AppModele, surErreur: (Exception) -> Unit, bloc: suspend () -> Unit) {
    try {
        bloc()
    } catch (e: ErreurApi.NonAuthentifie) {
        modele.sessionPerdue()
    } catch (e: ErreurApi.AppliTropAncienne) {
        MiseAJour.exiger(e.message)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        surErreur(e)
    }
}

@Composable
fun EcranVisio(modele: AppModele, personnel: Boolean) {
    var source by remember { mutableStateOf<SourceVisio?>(null) }
    var version by remember { mutableIntStateOf(0) }
    val courante = source
    if (courante != null) {
        SalleSeance(modele, courante) { source = null; version++ }
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Aujourd'hui en visio")
        Text(Visio.RAPPEL, style = MaterialTheme.typography.bodySmall)
        if (personnel) AppelsEntrants(modele) { source = it }
        Chargeur("visio-jour-$version", modele::sessionPerdue, {
            val salles = modele.client!!.visioDuJour()
            // Le nom de la famille attendue n'est qu'un confort : son absence ne masque pas la salle.
            val creneaux = if (personnel && salles.any { it.contexte == "rdv" }) {
                try {
                    modele.client!!.visioMesCreneaux()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: ErreurApi.NonAuthentifie) {
                    throw e
                } catch (e: Exception) {
                    emptyList()
                }
            } else {
                emptyList()
            }
            Lecture(salles.map { it to Visio.libelle(it, creneaux) }, false, System.currentTimeMillis())
        }) { salles, recharger ->
            if (salles.isEmpty()) Text(Visio.AUCUNE_SALLE)
            salles.forEach { (s, libelle) ->
                LigneSalle(s, libelle) { source = SourceVisio.Salle(s.contexte, s.contexteId) }
                HorizontalDivider()
            }
            TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
        }
    }
}

@Composable
private fun LigneSalle(s: SalleDuJour, libelle: String, entrer: () -> Unit) {
    Column(Modifier.fillMaxWidth().testTag("visio-salle-${s.contexteId}")) {
        Text(libelle, style = MaterialTheme.typography.titleMedium)
        Text("${Individu.dateHeure(s.debut)} – ${Individu.dateHeure(s.fin).substringAfter("à ")}", color = MaterialTheme.colorScheme.onSurfaceVariant)
        Button(onClick = entrer, modifier = Modifier.heightIn(min = 48.dp)) { Text(Visio.libelleEntree(s.hote)) }
    }
}

/** Appels qui sonnent pour moi, relus souvent tant que l'écran est au premier plan. */
@Composable
private fun AppelsEntrants(modele: AppModele, repondre: (SourceVisio) -> Unit) {
    val cycle = LocalLifecycleOwner.current
    val portee = rememberCoroutineScope()
    var appels by remember { mutableStateOf<List<AppelEntrant>>(emptyList()) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var releve by remember { mutableIntStateOf(0) }
    LaunchedEffect(releve) {
        cycle.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                // Une relecture manquée se rattrape à la suivante.
                tenter(modele, {}) { appels = modele.client!!.visioAppelsEntrants() }
                delay(Visio.RELECTURE_MS)
            }
        }
    }
    MessageErreur(erreur)
    if (appels.isEmpty()) return
    Text("On vous appelle", style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
    appels.forEach { a ->
        Text("${a.appelant} · ${Individu.dateHeure(a.le)}")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { repondre(SourceVisio.Decrocher(a.appelId)) }, modifier = Modifier.heightIn(min = 48.dp).testTag("visio-repondre-${a.appelId}")) { Text("Répondre") }
            OutlinedButton(
                onClick = {
                    erreur = null
                    portee.launch {
                        tenter(modele, { erreur = it.message }) { modele.client!!.visioRefuser(a.appelId) }
                        releve++
                    }
                },
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text("Refuser") }
        }
    }
}

/** Entrée dans une salle : salle d'attente, image et son, présents, admission par l'hôte, sortie. [fermer] revient à la liste. */
@Composable
fun SalleSeance(modele: AppModele, source: SourceVisio, fermer: () -> Unit) {
    val client = modele.client!!
    val cycle = LocalLifecycleOwner.current
    val portee = rememberCoroutineScope()
    var entree by remember { mutableStateOf<VisioRdv.Issue.Entree?>(null) }
    var attente by remember { mutableStateOf(false) }
    var session by remember { mutableStateOf<String?>(null) }
    var hote by remember { mutableStateOf(false) }
    var participants by remember { mutableStateOf<List<ParticipantSalle>>(emptyList()) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var terminer by remember { mutableStateOf(false) }
    var essai by remember { mutableIntStateOf(0) }
    val parti = remember { AtomicBoolean(false) }

    // Hors de l'écran : la sortie est notée même s'il est déjà fermé.
    suspend fun sortir(s: String) {
        try {
            client.visioQuitter(s)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            // Déjà dehors ou salle fermée.
        }
    }

    suspend fun demander() {
        tenter(modele, { attente = false; entree = null; erreur = Visio.messageErreur(source, it) }) {
            // La demande survit à la fermeture de l'écran : une entrée (ou un appel qui sonne) aboutie trop tard est aussitôt quittée.
            val e = modele.viewModelScope.async {
                client.visioEntrer(source).also { r -> r.sessionId?.let { if (parti.get()) sortir(it) else session = it } }
            }.await()
            hote = Visio.estHote(e.role)
            when (val i = VisioRdv.issue(e)) {
                is VisioRdv.Issue.EnAttente -> attente = true
                is VisioRdv.Issue.Entree -> { attente = false; entree = i }
                is VisioRdv.Issue.Refus -> { attente = false; erreur = i.message }
            }
        }
    }

    // Quitter l'écran (bouton, retour, autre onglet) note la sortie côté serveur.
    DisposableEffect(Unit) {
        onDispose {
            val s = session
            parti.set(true)
            if (s != null) modele.viewModelScope.launch { sortir(s) }
        }
    }
    BackHandler { fermer() }

    LaunchedEffect(essai) { erreur = null; demander() }
    LaunchedEffect(attente) {
        if (!attente) return@LaunchedEffect
        cycle.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (attente) {
                delay(VisioRdv.RELANCE_ATTENTE_MS)
                demander()
            }
        }
    }
    LaunchedEffect(entree != null, session) {
        val s = session ?: return@LaunchedEffect
        if (entree == null) return@LaunchedEffect
        while (entree != null) {
            tenter(modele, { x ->
                when {
                    x is ErreurApi.Introuvable -> { entree = null; session = null; erreur = Visio.SALLE_FERMEE }
                    // L'hôte nous fait patienter : image et son coupés, on redemande l'entrée.
                    x is ErreurApi.Refus && x.statut == 409 -> { entree = null; participants = emptyList(); attente = true }
                }
            }) {
                val etat = client.visioEtat(s)
                participants = etat.participants
                hote = Visio.estHote(etat.role)
            }
            delay(Visio.RELECTURE_MS)
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = fermer, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Retour") }
        MessageErreur(erreur)
        val salle = entree
        if (salle != null) {
            SalleVisio(salle.url, salle.jeton, quitter = fermer)
            Text("Participants", style = MaterialTheme.typography.titleMedium)
            Visio.presents(participants).forEach { Text(Visio.libelleParticipant(it)) }
            if (hote) {
                Text("Salle d'attente", style = MaterialTheme.typography.titleMedium)
                val enAttente = Visio.enAttente(participants)
                if (enAttente.isEmpty()) Text(Visio.PERSONNE_EN_ATTENTE)
                enAttente.forEach { p ->
                    Text(Visio.libelleParticipant(p))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        listOf(true to "Admettre", false to "Refuser").forEach { (admettre, libelle) ->
                            OutlinedButton(
                                onClick = {
                                    val s = session ?: return@OutlinedButton
                                    erreur = null
                                    portee.launch {
                                        tenter(modele, { erreur = it.message }) {
                                            client.visioAdmettre(s, p.personneId, admettre)
                                            participants = client.visioEtat(s).participants
                                        }
                                    }
                                },
                                modifier = Modifier.heightIn(min = 48.dp).testTag("visio-${if (admettre) "admettre" else "refuser"}-${p.personneId}"),
                            ) { Text(libelle) }
                        }
                    }
                }
                Button(onClick = { terminer = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("visio-terminer")) { Text("Terminer pour tous") }
            }
        } else if (attente) {
            Text(Visio.ATTENTE, Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("visio-attente"))
        } else if (erreur == null) {
            Text("Connexion à la salle…")
        } else if (source !is SourceVisio.Appeler) {
            // Un appel ne se relance pas d'ici : cela ferait sonner les collègues une seconde fois.
            OutlinedButton(onClick = { essai++ }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Réessayer") }
        }
    }
    if (terminer) AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { terminer = false },
        title = { Text("Terminer la séance pour tout le monde ?") },
        text = { Text("Chacun sort de la salle. Rien n'est enregistré.") },
        confirmButton = {
            TextButton(onClick = {
                terminer = false
                val s = session ?: return@TextButton
                portee.launch {
                    tenter(modele, { erreur = it.message }) {
                        client.visioTerminer(s)
                        session = null
                        fermer()
                    }
                }
            }) { Text("Terminer pour tous") }
        },
        dismissButton = { TextButton(onClick = { terminer = false }) { Text("Annuler") } },
    )
}
