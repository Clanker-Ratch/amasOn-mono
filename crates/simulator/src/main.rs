use std::time::Duration;
use std::{env, process::ExitCode};

use clap::Parser;
use simulator::fleet::{force_deviation, malaga_fleet};
use simulator::output::{Output, run};

/// The driver app and the simulator send one position every 5 seconds.
const SEND_INTERVAL: Duration = Duration::from_secs(5);

/// Drives 10 fake vans on fixed routes in Málaga and sends their positions.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Time acceleration: 10 makes the vans drive 10 times faster.
    #[arg(long, default_value_t = 1.0, value_parser = parse_speed)]
    speed: f64,

    /// WebSocket that receives the positions.
    #[arg(
        long,
        env = "SIMULATOR_WS_URL",
        default_value = "ws://localhost:3000/ws/positions"
    )]
    url: String,

    /// Makes this van (for example `van-3`) leave its route after a minute, to
    /// show the deviation alarm.
    #[arg(long, value_name = "VAN")]
    deviation: Option<String>,

    /// Print the positions as JSON lines instead of sending them.
    #[arg(long)]
    stdout: bool,
}

fn parse_speed(value: &str) -> Result<f64, String> {
    match value.parse::<f64>() {
        Ok(speed) if speed.is_finite() && speed > 0.0 => Ok(speed),
        _ => Err("must be a number greater than 0".to_owned()),
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let output = if cli.stdout {
        Output::Stdout
    } else {
        let Some(token) = env::var("SIMULATOR_TOKEN")
            .ok()
            .filter(|token| !token.is_empty())
        else {
            eprintln!("SIMULATOR_TOKEN must contain the JWT issued for the simulator account");
            return ExitCode::FAILURE;
        };
        Output::WebSocket {
            url: cli.url,
            token,
        }
    };

    let mut fleet = malaga_fleet();
    if let Some(van) = &cli.deviation
        && !force_deviation(&mut fleet, van)
    {
        eprintln!("--deviation: there is no van called {van} (use van-1 to van-10)");
        return ExitCode::FAILURE;
    }

    match run(&fleet, cli.speed, SEND_INTERVAL, output).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("simulator stopped: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn speed_must_be_positive() {
        assert_eq!(parse_speed("10"), Ok(10.0));
        assert!(parse_speed("0").is_err());
        assert!(parse_speed("-2").is_err());
        assert!(parse_speed("NaN").is_err());
        assert!(parse_speed("fast").is_err());
    }
}
