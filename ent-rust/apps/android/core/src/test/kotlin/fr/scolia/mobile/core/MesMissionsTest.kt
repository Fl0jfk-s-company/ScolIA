package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Mes missions et pouvoirs de signature mobile (socle 6, P4 et P6) : décodage, requêtes émises, règles d'écran, droits. */
class MesMissionsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun les_missions_et_les_pouvoirs_se_lisent_sur_soi() = runTest {
        val s = FauxServeur(mapOf(
            "GET /personnels/moi/missions" to ReponseHttp(200,
                """[{"id":"m1","type_code":"referent","type_libelle":"Référent","agent":"X","du":"2025-09-01","au":"2026-06-30","origine":"nomination","perimetres":[{"nature":"eleves","cible_id":null,"discipline_code":null}],"annulee":false,"active":false,"droits_appliques":true},
                    {"id":"m2","type_code":"professeur_principal","type_libelle":"Professeur principal","agent":"X","du":"2026-09-01","au":null,"origine":"nomination","perimetres":[{"nature":"groupe","discipline_code":null},{"nature":"groupe","discipline_code":null}],"annulee":false,"active":true,"droits_appliques":true},
                    {"id":"m3","type_code":"tuteur","type_libelle":"Tuteur","agent":"X","du":"2026-10-01","au":null,"origine":"nomination","perimetres":[],"annulee":true,"active":false,"droits_appliques":false}]"""),
            "GET /personnels/moi/signature" to ReponseHttp(200,
                """[{"id":"h1","agent_id":"a","documents":["certificat_scolarite"],"du":"2026-01-01","au":null,"origine":"habilitation","formule":null,"revoquee":true,"active":false},
                    {"id":"h2","agent_id":"a","documents":["*"],"du":"2026-12-01","au":"2027-01-31","origine":"interim","formule":"Par intérim","revoquee":false,"active":true}]"""),
        ))
        val c = client(s)
        val m = MesMissions.triMissions(c.mesMissions())
        // L'annulée disparaît ; l'active passe avant la terminée.
        assertEquals(listOf("m2", "m1"), m.map { it.id })
        assertEquals("En cours", MesMissions.etatMission(m[0]))
        assertEquals("Terminée ou à venir", MesMissions.etatMission(m[1]))
        assertEquals("depuis le 01/09/2026 · Groupe", MesMissions.ligneMission(m[0]))
        assertEquals("du 01/09/2025 au 30/06/2026 · Élèves", MesMissions.ligneMission(m[1]))
        val p = MesMissions.triPouvoirs(c.mesPouvoirsSignature())
        assertEquals(listOf("h2", "h1"), p.map { it.id })
        assertEquals("Intérim", MesMissions.origineSignature(p[0].origine))
        assertEquals("Tous les documents", MesMissions.documents(p[0]))
        assertEquals("Valide aujourd'hui", MesMissions.etatPouvoir(p[0]))
        assertEquals("Révoqué", MesMissions.etatPouvoir(p[1]))
        assertEquals("certificat scolarite", MesMissions.documents(p[1]))
        assertEquals(listOf("GET", "GET"), s.recues.map { it.methode })
    }

    @Test
    fun les_libelles_de_perimetre_et_de_periode() {
        assertEquals("Discipline (maths)", MesMissions.libellePerimetre(PerimetreMission("discipline", "maths")))
        assertEquals("Niveau scolaire", MesMissions.libellePerimetre(PerimetreMission("niveau_scolaire")))
        assertEquals("du 01/09/2026 au 04/07/2027", MesMissions.periode("2026-09-01", "2027-07-04"))
        assertEquals("Aucun document", MesMissions.documents(PouvoirSignature("h", emptyList(), "2026-01-01")))
        assertEquals("Non valide aujourd'hui", MesMissions.etatPouvoir(PouvoirSignature("h", listOf("x"), "2026-01-01")))
    }

    @Test
    fun les_missions_se_montrent_au_personnel_seulement() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("notes.saisir", "mes_classes"))).contient(MesMissions.MODULE))
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("periodes.verrouiller", "etablissement"))).contient(MesMissions.MODULE))
        // Sans droit, le personnel n'a que le socle.
        assertFalse(Capacites.espacePour(me("secretariat"), emptyList()).contient(MesMissions.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), listOf(Droit("x.y", "etablissement"))).contient(MesMissions.MODULE))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), listOf(Droit("x.y", "etablissement"))).contient(MesMissions.MODULE))
        assertEquals("/personnels/moi/", MesMissions.PREFIXE_CHEMINS)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "mes_missions",
            mapOf(
                "missions" to { c -> c.mesMissions() },
                "pouvoirs_signature" to { c -> c.mesPouvoirsSignature() },
            ),
        )
    }
}
