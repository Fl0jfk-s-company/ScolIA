package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.Instant
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Vie scolaire du jour (socle 12, AS6 / AS14b-bis) : décodage, requêtes émises, règles d'affichage. */
class VieScolaireJourTest {
    private class Faux(private val reponse: String, private val statut: Int = 200) : Transport {
        val recues = mutableListOf<RequeteHttp>()
        override suspend fun executer(requete: RequeteHttp): ReponseHttp {
            recues += requete
            return ReponseHttp(statut, reponse)
        }
    }

    private fun client(t: Transport) = ApiClient(FauxServeur.BASE, t, { "jeton" }, appli = "android/1.4.2 (build 142)", nouvelleCle = { "cle-neuve" })

    private val MOI = "u-moi"
    private val FUTUR = "2999-01-01T10:00:00.123456Z"
    private val PASSE = "2000-01-01T10:00:00Z"
    private val MAINTENANT = Instant.parse("2027-03-08T09:00:00Z")

    private fun entree(
        categorie: String = "non_arrivee",
        alerte: String? = "a1",
        prisPar: String? = null,
        prisJusqua: String? = null,
        eleve: String? = "e1",
    ) = EntreeFile(
        cle = "k-$categorie", categorie = categorie, eleveId = eleve, nom = "Potter", prenom = "Harry", classe = "4B",
        alerteId = alerte, prisPar = prisPar, prisJusqua = prisJusqua,
    )

    @Test
    fun file_du_matin_decodee_et_requete_avec_le_jour() = runTest {
        val json = """{"jour":"2027-03-08","heure_locale":"08:45:00","compteurs":{"urgence":1,"non_arrivee":1},"entrees":[
            {"cle":"b","categorie":"non_arrivee","raisons":["non_arrivee","sans_nouvelles"],"niveau":2,"rang":2,"eleve_id":"e2","nom":"Weasley","prenom":"Ron","classe":"4B","mineur":true,"vigilance":false,"depuis":"08:30:00","minutes_depuis":15,"alerte_id":"a1","contacts_joints":0,"contacts_sans_succes":2,"pris_par":null,"pris_jusqua":null},
            {"cle":"a","categorie":"urgence","raisons":["urgence"],"niveau":1,"rang":1,"eleve_id":"e1","nom":"Potter","prenom":"Harry","vigilance":true,"contacts_joints":0,"contacts_sans_succes":0}]}"""
        val s = Faux(json)
        val f = client(s).fileDuMatin("2027-03-08")
        assertEquals("GET", s.recues.single().methode)
        assertTrue(s.recues.single().url.endsWith("/assiduite/file-du-matin?jour=2027-03-08"))
        assertEquals(listOf("a", "b"), VieScolaireJour.file(f).map { it.cle }, "ordre du serveur : rang")
        assertEquals(mapOf("urgence" to 1, "non_arrivee" to 1), VieScolaireJour.compteurs(f))
        assertEquals(listOf("b"), VieScolaireJour.file(f, "non_arrivee").map { it.cle })
        val b = f.entrees.first { it.cle == "b" }
        assertEquals("4B · Depuis 8 h 30 (15 min) · mineur · contacts : 0 joint(s), 2 sans succès · aussi : Sans nouvelles", VieScolaireJour.detail(b))
        assertEquals("Ron Weasley", VieScolaireJour.nomEleve(b))
    }

    @Test
    fun file_sans_jour_n_ajoute_pas_de_parametre() = runTest {
        val s = Faux("""{"jour":"2027-03-08","heure_locale":"08:45:00","entrees":[]}""")
        client(s).fileDuMatin()
        assertTrue(s.recues.single().url.endsWith("/assiduite/file-du-matin"))
    }

    @Test
    fun exclus_du_jour() = runTest {
        val s = Faux("""{"heure_locale":"09:00:00","exclus":[{"appel_id":"p1","eleve_id":"e1","nom":"Potter","prenom":"Harry","classe":"4B","mineur":true,"depuis":"08:40:00","minutes_depuis":20,"urgent":true,"creneau_id":null}]}""")
        val x = client(s).exclusDuJour()
        assertEquals("Harry Potter", VieScolaireJour.libelleExclu(x.exclus.single()))
        assertEquals("4B · exclu à 8 h 40 (20 min) · mineur · urgent : toujours pas arrivé", VieScolaireJour.detailExclu(x.exclus.single()))
    }

    @Test
    fun prendre_et_traiter_envoient_les_bons_corps_et_la_cle() = runTest {
        val alerte = """{"id":"a1","eleve_id":"e1","kind":"non_arrivee","jour":"2027-03-08","statut":"prise","pris_par":"u-moi","pris_jusqua":"2027-03-08T09:15:00Z","cloture_code":null,"cree_le":"2027-03-08T08:50:00Z"}"""
        val s = Faux(alerte)
        val c = client(s)
        assertEquals("prise", c.prendreAlerte("a1", "k1").statut)
        assertEquals("POST", s.recues[0].methode)
        assertTrue(s.recues[0].url.endsWith("/assiduite/alertes/a1/prendre"))
        assertEquals("k1", s.recues[0].entetes.entries.first { it.key.equals("Idempotency-Key", true) }.value)
        c.traiterAlerte("a1", "arrive")
        assertTrue(s.recues[1].url.endsWith("/assiduite/alertes/a1/traiter"))
        assertEquals("""{"code":"arrive"}""", s.recues[1].corps)
    }

    @Test
    fun prevenir_maintenant_corps_et_message() = runTest {
        val s = Faux("""{"id":"i1","avis_id":"v1","deja_fait":false,"destinataires":2,"sans_destinataire":false,"avis_retire":false}""")
        val r = client(s).prevenirMaintenant("e1", "eleve_en_danger")
        assertTrue(s.recues.single().url.endsWith("/assiduite/eleves/e1/prevenir-maintenant"))
        assertEquals("""{"raison_code":"eleve_en_danger"}""", s.recues.single().corps)
        assertEquals("La famille est prévenue (2 destinataires).", VieScolaireJour.messagePrevenir(r))
        assertEquals("La famille est prévenue (1 destinataire).", VieScolaireJour.messagePrevenir(r.copy(destinataires = 1)))
        assertTrue(VieScolaireJour.messagePrevenir(r.copy(dejaFait = true)).startsWith("Déjà fait"))
        assertTrue(VieScolaireJour.messagePrevenir(r.copy(sansDestinataire = true)).contains("appelez la famille"))
    }

    @Test
    fun verrou_je_prends() {
        // Sans alerte : rien à prendre ni à clôturer.
        assertFalse(VieScolaireJour.peutPrendre(entree(alerte = null), MOI, MAINTENANT))
        assertFalse(VieScolaireJour.peutCloturer(entree(alerte = null), MOI, MAINTENANT))
        // Libre.
        assertTrue(VieScolaireJour.peutPrendre(entree(), MOI, MAINTENANT))
        // Tenue par un collègue, verrou valide : ni prendre ni clôturer.
        val autre = entree(prisPar = "u-autre", prisJusqua = FUTUR)
        assertTrue(VieScolaireJour.prisParUnAutre(autre, MOI, MAINTENANT))
        assertFalse(VieScolaireJour.peutPrendre(autre, MOI, MAINTENANT))
        assertFalse(VieScolaireJour.peutCloturer(autre, MOI, MAINTENANT))
        // Verrou d'un collègue expiré : de nouveau libre.
        assertTrue(VieScolaireJour.peutPrendre(entree(prisPar = "u-autre", prisJusqua = PASSE), MOI, MAINTENANT))
        // Tenue par moi : je peux clôturer, inutile de reprendre.
        val moi = entree(prisPar = MOI, prisJusqua = FUTUR)
        assertTrue(VieScolaireJour.prisParMoi(moi, MOI, MAINTENANT))
        assertFalse(VieScolaireJour.peutPrendre(moi, MOI, MAINTENANT))
        assertTrue(VieScolaireJour.peutCloturer(moi, MOI, MAINTENANT))
        // Horodatage illisible : on ne bloque pas, le serveur décide.
        assertFalse(VieScolaireJour.prisParUnAutre(entree(prisPar = "u-autre", prisJusqua = "n'importe quoi"), MOI, MAINTENANT))
    }

    @Test
    fun prevenir_seulement_pour_une_ligne_d_eleve() {
        assertTrue(VieScolaireJour.peutPrevenir(entree()))
        assertFalse(VieScolaireJour.peutPrevenir(entree(categorie = "appel_non_fait")))
        assertFalse(VieScolaireJour.peutPrevenir(entree(categorie = "incoherence")))
        assertFalse(VieScolaireJour.peutPrevenir(entree(eleve = null)))
    }

    @Test
    fun libelles_listes_fermees_et_intentions() {
        assertEquals(6, VieScolaireJour.CLOTURES.size)
        assertFalse("corrige" in VieScolaireJour.CLOTURES, "« corrigé » est réservé au système")
        assertEquals(5, VieScolaireJour.RAISONS_PREVENIR.size)
        VieScolaireJour.CLOTURES.forEach { assertTrue(VieScolaireJour.libelleCloture(it) != it, it) }
        VieScolaireJour.RAISONS_PREVENIR.forEach { assertTrue(VieScolaireJour.libelleRaisonPrevenir(it) != it, it) }
        VieScolaireJour.CATEGORIES.forEach { assertTrue(VieScolaireJour.libelleCategorie(it) != "Autre", it) }
        assertEquals("autre", VieScolaireJour.libelleRaisonPrevenir("autre"))
        assertEquals("vs-prevenir:e1:autre_urgence", VieScolaireJour.intentionPrevenir("e1", "autre_urgence"))
        assertTrue(VieScolaireJour.intentionCloturer("a1", "arrive") != VieScolaireJour.intentionCloturer("a1", "sans_suite"))
        assertNull(VieScolaireJour.nomEleve(entree(eleve = null).copy(nom = null, prenom = null)).takeIf { it != "Élève" })
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = kotlinx.coroutines.test.runTest {
        ContratModule.verifier(
            "vie_scolaire_jour",
            mapOf(
                "file_du_matin" to { c -> c.fileDuMatin("2027-03-08") },
                "exclus_du_jour" to { c -> c.exclusDuJour() },
                "prevenir_maintenant" to { c -> c.prevenirMaintenant("e1", "autre_urgence") },
            ),
        )
    }
}
